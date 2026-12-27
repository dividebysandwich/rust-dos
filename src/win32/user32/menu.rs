//! Menus: a window's menu bar, popup menus and the system menu, the
//! functions that build and change them, and the loop that tracks one
//! while the user picks from it.
//!
//! A menu is a list of items in `State::menus`, its handle 0x0002_0000
//! plus four times its place. An item has a type and a state (MFT_ and
//! MFS_ bits, with MF_POPUP in the type when it opens a submenu), its
//! command id, text, bitmaps and data, as Windows keeps them. Where an
//! item is drawn is worked out when it is drawn: a menu bar's items in
//! the coordinates of its window, a popup menu's in those of its #32768
//! window.
//!
//! TrackPopupMenu and the menu bar (DefWindowProcA's SC_MOUSEMENU and
//! SC_KEYMENU) run the same loop, a task with its own GetMessageA loop.
//! It shows the popups as #32768 windows, takes the keyboard and mouse
//! messages for itself and dispatches the others, and posts the command
//! picked to the owner, or returns it with TPM_RETURNCMD. The owner
//! sizes the owner-drawn items of a popup in WM_MEASUREITEM before it
//! shows, and draws them in WM_DRAWITEM: all of them each time the
//! popup is drawn, and the two whose selection changed; the loop sends
//! both. The owner-drawn items of a menu bar are measured once, as
//! DefWindowProcA answers the first WM_NCCALCSIZE after they were added,
//! and drawn each time the bar is painted (its non-client painting, a menu
//! task) and when tracking changes their selection.

use super::message::{
    Msg, SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_MOVE, SC_RESTORE, SC_SIZE, WM_CANCELMODE, WM_CHAR,
    WM_COMMAND, WM_CREATE, WM_DRAWITEM, WM_ENTERMENULOOP, WM_ERASEBKGND, WM_EXITMENULOOP,
    WM_INITMENU, WM_INITMENUPOPUP, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDBLCLK, WM_MEASUREITEM, WM_MENUCHAR, WM_MENUSELECT, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
    WM_NCCREATE, WM_NCPAINT, WM_PAINT, WM_QUIT, WM_RBUTTONDBLCLK, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SYSCHAR, WM_SYSCOMMAND, WM_SYSDEADCHAR, WM_SYSKEYDOWN,
};
use super::sysparams::{
    self, COLOR_BTNHIGHLIGHT, COLOR_BTNSHADOW, COLOR_GRAYTEXT, COLOR_HIGHLIGHT,
    COLOR_HIGHLIGHTTEXT, COLOR_MENU, COLOR_MENUTEXT, metric,
};
use super::window::{
    HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW, WS_CHILD, WS_EX_CLIENTEDGE, WS_EX_STATICEDGE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_MAXIMIZE, WS_MAXIMIZEBOX, WS_MINIMIZE, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
    Window,
};
use super::{
    DESKTOP, ERROR_CHILD_WINDOW_MENU, ERROR_INVALID_MENU_HANDLE, ERROR_INVALID_PARAMETER,
    ERROR_INVALID_WINDOW_HANDLE, ERROR_RESOURCE_NAME_NOT_FOUND, FALSE, State, TRUE, address_of,
    bytes_at, current_pid, make_long, paint, point_of, read_words, set_error, text, user,
    write_words,
};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::gdi32::dc::{DCX_USESTYLE, DCX_WINDOW, TRANSPARENT};
use crate::win32::gdi32::{self, Rect, Region, font};
use crate::win32::kernel32;
use crate::win32::nls;
use crate::win32::task::{self, Next, Task};

/// Menu flags (MF_) and the item types (MFT_) and states (MFS_) they
/// share their bits with.
pub const MF_BYCOMMAND: u32 = 0x0000;
pub const MF_ENABLED: u32 = 0x0000;
pub const MF_GRAYED: u32 = 0x0001;
pub const MF_DISABLED: u32 = 0x0002;
pub const MF_BITMAP: u32 = 0x0004;
pub const MF_CHECKED: u32 = 0x0008;
pub const MF_POPUP: u32 = 0x0010;
pub const MF_MENUBARBREAK: u32 = 0x0020;
pub const MF_MENUBREAK: u32 = 0x0040;
pub const MF_HILITE: u32 = 0x0080;
/// In WM_MENUSELECT's flags.
const MF_MOUSESELECT: u32 = 0x8000;
pub const MF_END: u32 = 0x0080;
pub const MF_OWNERDRAW: u32 = 0x0100;
pub const MF_BYPOSITION: u32 = 0x0400;
pub const MF_SEPARATOR: u32 = 0x0800;
pub const MF_DEFAULT: u32 = 0x1000;
pub const MF_SYSMENU: u32 = 0x2000;
pub const MF_HELP: u32 = 0x4000;
pub const MF_RIGHTJUSTIFY: u32 = 0x4000;
pub const MFT_BITMAP: u32 = MF_BITMAP;
pub const MFT_OWNERDRAW: u32 = MF_OWNERDRAW;
pub const MFT_SEPARATOR: u32 = MF_SEPARATOR;
pub const MFT_RADIOCHECK: u32 = 0x0200;
pub const MFS_CHECKED: u32 = MF_CHECKED;
pub const MFS_DEFAULT: u32 = MF_DEFAULT;
/// The bits of an item's type and state.
const TYPE_MASK: u32 = 0x6B64;
const STATE_MASK: u32 = 0x108B;

/// MENUITEMINFO's fMask bits.
const MIIM_STATE: u32 = 0x0001;
const MIIM_ID: u32 = 0x0002;
const MIIM_SUBMENU: u32 = 0x0004;
const MIIM_CHECKMARKS: u32 = 0x0008;
const MIIM_TYPE: u32 = 0x0010;
const MIIM_DATA: u32 = 0x0020;
const MIIM_STRING: u32 = 0x0040;
const MIIM_BITMAP: u32 = 0x0080;
const MIIM_FTYPE: u32 = 0x0100;
/// MENUITEMINFO's sizes: with hbmpItem, and Windows 95's without it.
const MII_SIZE: u32 = 48;
const MII_SIZE_95: u32 = 44;

/// TrackPopupMenu's flags.
pub const TPM_RIGHTBUTTON: u32 = 0x0002;
pub const TPM_CENTERALIGN: u32 = 0x0004;
pub const TPM_RIGHTALIGN: u32 = 0x0008;
pub const TPM_VCENTERALIGN: u32 = 0x0010;
pub const TPM_BOTTOMALIGN: u32 = 0x0020;
pub const TPM_NONOTIFY: u32 = 0x0080;
pub const TPM_RETURNCMD: u32 = 0x0100;

/// GetMenuDefaultItem's flags.
const GMDI_USEDISABLED: u32 = 0x0001;
const GMDI_GOINTOPOPUPS: u32 = 0x0002;

pub const SC_MOUSEMENU: u32 = 0xF090;
const SC_TASKLIST: u32 = 0xF130;
const HTSYSMENU: u32 = 3;
const MA_NOACTIVATE: u32 = 3;
const RT_MENU: u32 = 4;
const ERROR_MENU_ITEM_NOT_FOUND: u32 = 1456;
const ERROR_POPUP_ALREADY_ACTIVE: u32 = 1446;

const VK_MENU: u32 = 0x12;
const VK_ESCAPE: u32 = 0x1B;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_F10: u32 = 0x79;

/// Where menu handles start, and the most menus there are at once.
const MENU_BASE: u32 = 0x0002_0000;
const MAX_MENUS: usize = 0x4000;
/// No item.
const NONE: u32 = u32::MAX;
/// The atom of the popup menus' class, #32768.
const POPUP_ATOM: u32 = 0x8000;
/// The edge around a popup menu's items.
const POPUP_BORDER: i32 = 3;
/// How deep submenus go where a function looks through them.
const MAX_DEPTH: u32 = 32;
/// BDR_SUNKENOUTER: the edge of the selected item of a menu bar.
const BDR_SUNKENOUTER: u32 = 0x0002;

/// The menu tasks' place in `task::TASKS`.
const TASK_MENU: u16 = 20;

/// An item of a menu.
#[derive(Clone, Debug, Default)]
pub struct Item {
    /// MFT_ bits, and MF_POPUP when it opens `submenu`.
    pub kind: u32,
    /// MFS_ bits.
    pub state: u32,
    pub id: u32,
    pub submenu: u32,
    /// The bitmaps beside it when it is checked and when it isn't.
    pub checked: u32,
    pub unchecked: u32,
    pub data: u32,
    /// Its text: None for a separator, a bitmap or an owner-drawn item.
    pub text: Option<Vec<u8>>,
    /// The bitmap it shows (MF_BITMAP, MIIM_BITMAP).
    pub bitmap: u32,
    /// Where it was laid out last, and where its text after a tab
    /// starts.
    pub rect: Rect,
    pub tab: i32,
    /// An owner-drawn item's size, as the owner's WM_MEASUREITEM gave
    /// it before its popup showed, or as the frame of the window with its
    /// menu bar was worked out. (0, 0) for a bar's item that wasn't
    /// measured yet.
    pub measured: Since<OWNER_DRAWN, (i32, i32)>,
}

/// In the `Menu::flags` of a window's system menu bar: GetSystemMenu gave
/// the program the menu, which it may have changed.
const COPIED: u32 = 0x8000_0000;

/// A menu.
#[derive(Clone, Debug, Default)]
pub struct Menu {
    pub pid: u32,
    /// MF_POPUP for a popup menu, MF_SYSMENU for a system menu, and
    /// COPIED.
    pub flags: u32,
    pub items: Vec<Item>,
    /// Its size as it was laid out last.
    pub width: i32,
    pub height: i32,
    /// The window it belongs to: a menu bar's window, or a popup
    /// menu's #32768 window while it shows.
    pub hwnd: u32,
    /// The selected item while it is tracked, or NONE.
    pub focus: u32,
    pub help_id: u32,
    /// The owner-drawn items waiting for WM_DRAWITEM, in order: each
    /// item's place and the DRAWITEMSTRUCT's itemAction. Drawing the
    /// whole popup queues all of them with ODA_DRAWENTIRE, a change of
    /// the selection, in a popup or a menu bar, the two items it changed
    /// with ODA_SELECT, and tracking sends the messages.
    pub od_queue: Since<OWNER_DRAWN, Vec<(u32, u32)>>,
}

/// The W32 section's version that saves owner-drawn items' sizes and
/// their WM_DRAWITEM queue; an older state loads them empty.
pub const OWNER_DRAWN: u16 = 78;

// The menus.

fn slot(h: u32) -> Option<usize> {
    let offset = h.checked_sub(MENU_BASE)?;
    (offset % 4 == 0).then_some((offset / 4) as usize)
}

fn get(state: &State, h: u32) -> Option<&Menu> {
    state.menus.get(slot(h)?)?.as_ref()
}

/// Whether `h` is a menu.
pub(crate) fn exists(state: &State, h: u32) -> bool {
    get(state, h).is_some()
}

/// Whether the menu `h` (or one of its popups) has an item whose id is
/// `id`.
pub(crate) fn has_command(state: &State, h: u32, id: u32) -> bool {
    find(state, h, id, false).is_some()
}

fn get_mut(state: &mut State, h: u32) -> Option<&mut Menu> {
    state.menus.get_mut(slot(h)?)?.as_mut()
}

fn item(state: &State, (h, pos): (u32, usize)) -> Option<&Item> {
    get(state, h)?.items.get(pos)
}

fn item_mut(state: &mut State, (h, pos): (u32, usize)) -> Option<&mut Item> {
    get_mut(state, h)?.items.get_mut(pos)
}

/// A new, empty menu: its handle, or 0 when there are too many.
fn new_menu(state: &mut State, flags: u32, pid: u32) -> u32 {
    let menu = Menu {
        pid,
        flags,
        focus: NONE,
        ..Menu::default()
    };
    let i = match state.menus.iter().position(|m| m.is_none()) {
        Some(i) => i,
        None if state.menus.len() < MAX_MENUS => {
            state.menus.push(None);
            state.menus.len() - 1
        }
        None => return 0,
    };
    state.menus[i] = Some(menu);
    MENU_BASE + 4 * i as u32
}

/// Free the menu `h` and its submenus.
fn free(state: &mut State, h: u32, depth: u32) {
    let Some(menu) = slot(h)
        .and_then(|i| state.menus.get_mut(i))
        .and_then(Option::take)
    else {
        return;
    };
    if depth < MAX_DEPTH {
        for it in menu.items {
            if it.kind & MF_POPUP != 0 {
                free(state, it.submenu, depth + 1);
            }
        }
    }
}

/// The menu `h` goes, with its submenus: for DestroyWindow.
pub fn destroy(cpu: &mut Cpu, h: u32) {
    free(user(cpu), h, 0);
}

/// The item `pos` of the menu `h`, by its place or by its command. By
/// command, the submenus are looked through first; a popup item with
/// that id is what is found when nothing else is.
fn find(state: &State, h: u32, pos: u32, by_position: bool) -> Option<(u32, usize)> {
    find_in(state, h, pos, by_position, 0)
}

fn find_in(state: &State, h: u32, pos: u32, by_position: bool, depth: u32) -> Option<(u32, usize)> {
    if h == 0xFFFF {
        return None;
    }
    let m = get(state, h)?;
    if by_position {
        return ((pos as usize) < m.items.len()).then_some((h, pos as usize));
    }
    let mut fallback = None;
    for (i, it) in m.items.iter().enumerate() {
        if it.kind & MF_POPUP != 0 {
            if depth < MAX_DEPTH
                && let Some(found) = find_in(state, it.submenu, pos, false, depth + 1)
            {
                return Some(found);
            }
            if it.id == pos {
                fallback = Some((h, i));
            }
        } else if it.id == pos {
            return Some((h, i));
        }
    }
    fallback
}

/// `find`, by MF_BYPOSITION in `flags`, failing with
/// ERROR_INVALID_MENU_HANDLE when `h` isn't a menu.
fn lookup(cpu: &mut Cpu, h: u32, pos: u32, flags: u32) -> Option<(u32, usize)> {
    let state = user(cpu);
    if get(state, h).is_none() {
        set_error(cpu, ERROR_INVALID_MENU_HANDLE);
        return None;
    }
    find(state, h, pos, flags & MF_BYPOSITION != 0)
}

/// A new item in `h` before the item `pos` (by MF_BYPOSITION in
/// `flags`, or by command, at the end when there is no such item):
/// where it is, which may be in a submenu.
fn insert_at(state: &mut State, h: u32, pos: u32, flags: u32) -> Option<(u32, usize)> {
    let count = get(state, h)?.items.len();
    let at = if flags & MF_BYPOSITION != 0 {
        (h, (pos as usize).min(count))
    } else {
        find(state, h, pos, false).unwrap_or((h, count))
    };
    get_mut(state, at.0)?.items.insert(at.1, Item::default());
    Some(at)
}

fn remove_at(state: &mut State, (h, pos): (u32, usize)) -> Option<Item> {
    let m = get_mut(state, h)?;
    (pos < m.items.len()).then(|| m.items.remove(pos))
}

/// Unselect the selected item of `m`.
fn clear_focus(m: &mut Menu) {
    if let Some(it) = m.items.get_mut(m.focus as usize) {
        it.state &= !MF_HILITE;
    }
    m.focus = NONE;
}

fn focus(state: &State, h: u32) -> u32 {
    get(state, h).map_or(NONE, |m| m.focus)
}

/// LOWORD and HIWORD of a wParam.
fn make_wp(lo: u32, hi: u32) -> u32 {
    (lo & 0xFFFF) | (hi & 0xFFFF) << 16
}

// What the functions change an item by, as MENUITEMINFO has it.

#[derive(Clone, Debug, Default)]
struct Info {
    mask: u32,
    kind: u32,
    state: u32,
    id: u32,
    submenu: u32,
    checked: u32,
    unchecked: u32,
    data: u32,
    text: Option<Vec<u8>>,
    bitmap: u32,
}

fn is_string(flags: u32) -> bool {
    flags & (MF_BITMAP | MF_OWNERDRAW | MF_SEPARATOR) == 0
}

/// What InsertMenuA, AppendMenuA and ModifyMenuA make of their flags, id
/// and string: `raw` is the string argument, `text` the string it points
/// to when it is a string item.
fn info_of(flags: u32, id: u32, raw: u32, text: Option<Vec<u8>>) -> Info {
    let mut flags = flags;
    let mut info = Info {
        mask: MIIM_STATE | MIIM_ID | MIIM_FTYPE,
        id,
        ..Info::default()
    };
    if is_string(flags) {
        info.mask |= MIIM_STRING | MIIM_BITMAP;
        match text {
            None => flags |= MF_SEPARATOR,
            // 08h at its start is kept and makes no help item (Windows 98
            // SE, fixtures/probe-menu-right-text).
            Some(t) => info.text = Some(t),
        }
    } else if flags & MF_BITMAP != 0 {
        info.mask |= MIIM_BITMAP | MIIM_STRING;
        info.bitmap = raw;
    }
    if flags & MF_OWNERDRAW != 0 {
        info.mask |= MIIM_DATA;
        info.data = raw;
    }
    if flags & MF_POPUP != 0 {
        info.mask |= MIIM_SUBMENU;
        info.submenu = id;
    }
    if flags & MF_SEPARATOR != 0 {
        flags |= MF_GRAYED | MF_DISABLED;
    }
    info.state = flags & STATE_MASK & !MFS_DEFAULT;
    info.kind = flags & TYPE_MASK;
    info
}

/// `info_of` for a function's arguments.
fn info_from(cpu: &mut Cpu, flags: u32, id: u32, raw: u32) -> Option<Info> {
    let text = if is_string(flags) && raw != 0 {
        Some(bytes_at(cpu, raw)?)
    } else {
        None
    };
    Some(info_of(flags, id, raw, text))
}

/// The MENUITEMINFOA at `at`, with MIIM_TYPE turned into the bits it
/// stands for; or the error for a wrong size or mix of bits.
fn read_info(cpu: &mut Cpu, at: u32) -> Option<Result<Info, u32>> {
    let size = cpu.bus.guest_read_32(at);
    if cpu.bus.guest_faulted() {
        return None;
    }
    if size != MII_SIZE && size != MII_SIZE_95 {
        return Some(Err(ERROR_INVALID_PARAMETER));
    }
    let w = read_words(cpu, at, size as usize / 4);
    if cpu.bus.guest_faulted() {
        return None;
    }
    let mut info = Info {
        mask: w[1],
        kind: w[2],
        state: w[3],
        id: w[4],
        submenu: w[5],
        checked: w[6],
        unchecked: w[7],
        data: w[8],
        text: None,
        bitmap: w.get(11).copied().unwrap_or(0),
    };
    let mask = info.mask;
    if (mask & MIIM_TYPE != 0 && mask & (MIIM_STRING | MIIM_FTYPE | MIIM_BITMAP) != 0)
        || (mask & MIIM_FTYPE != 0 && info.kind & MFT_BITMAP != 0)
    {
        return Some(Err(ERROR_INVALID_PARAMETER));
    }
    if mask & MIIM_TYPE != 0 {
        info.mask |= MIIM_FTYPE;
        if is_string(info.kind) {
            info.mask |= MIIM_STRING;
        } else if info.kind & MFT_BITMAP != 0 {
            info.mask |= MIIM_BITMAP;
            info.bitmap = w[9];
        }
    }
    if info.mask & MIIM_STRING != 0 && w[9] != 0 {
        info.text = Some(bytes_at(cpu, w[9])?);
    }
    Some(Ok(info))
}

/// Change the item at `at` by `info`. An item left with no text, no
/// bitmap and not owner-drawn becomes a separator.
fn set_info(state: &mut State, at: (u32, usize), info: &Info) -> Result<(), u32> {
    if item(state, at).is_none() {
        return Err(ERROR_MENU_ITEM_NOT_FOUND);
    }
    if info.mask & MIIM_SUBMENU != 0 && info.submenu != 0 {
        let Some(sub) = get_mut(state, info.submenu) else {
            return Err(ERROR_INVALID_PARAMETER);
        };
        sub.flags |= MF_POPUP;
    }
    let it = item_mut(state, at).unwrap();
    let drawn = it.kind & MF_OWNERDRAW != 0;
    if info.mask & MIIM_FTYPE != 0 {
        it.kind = (it.kind & !TYPE_MASK) | (info.kind & TYPE_MASK);
    }
    if info.mask & MIIM_STRING != 0 {
        it.text = info.text.clone();
    }
    if info.mask & MIIM_STATE != 0 {
        it.state = info.state & STATE_MASK;
    }
    if info.mask & MIIM_ID != 0 {
        it.id = info.id;
    }
    if info.mask & MIIM_SUBMENU != 0 {
        it.submenu = info.submenu;
        if info.submenu != 0 {
            it.kind |= MF_POPUP;
        } else {
            it.kind &= !MF_POPUP;
        }
    }
    if info.mask & MIIM_CHECKMARKS != 0 {
        it.checked = info.checked;
        it.unchecked = info.unchecked;
    }
    if info.mask & MIIM_DATA != 0 {
        it.data = info.data;
    }
    if info.mask & MIIM_BITMAP != 0 {
        it.bitmap = info.bitmap;
    }
    // An owner-drawn item keeps the size it was measured with, whatever
    // else changes (Windows 98 SE, fixtures/probe-owner-drawn-bar).
    if !drawn {
        *it.measured = (0, 0);
    }
    if it.text.is_none() && it.kind & MFT_OWNERDRAW == 0 && it.bitmap == 0 {
        it.kind |= MFT_SEPARATOR;
    }
    Ok(())
}

/// Insert an item made by `info` (InsertMenuA's way): whether it was.
fn insert_item(cpu: &mut Cpu, h: u32, pos: u32, flags: u32, info: &Info) -> u32 {
    let state = user(cpu);
    let Some(at) = insert_at(state, h, pos, flags) else {
        set_error(cpu, ERROR_INVALID_MENU_HANDLE);
        return FALSE;
    };
    if let Err(e) = set_info(state, at, info) {
        remove_at(state, at);
        set_error(cpu, e);
        return FALSE;
    }
    if let Some(it) = item_mut(state, at) {
        it.checked = 0;
        it.unchecked = 0;
    }
    TRUE
}

// Making and destroying menus.

pub fn create_menu(cpu: &mut Cpu, _args: &[u32]) -> Option<u32> {
    let pid = current_pid(cpu);
    Some(new_menu(user(cpu), 0, pid))
}

pub fn create_popup_menu(cpu: &mut Cpu, _args: &[u32]) -> Option<u32> {
    let pid = current_pid(cpu);
    Some(new_menu(user(cpu), MF_POPUP, pid))
}

/// An item of a menu `build_bar` makes.
pub enum BarItem {
    /// A command: its id, its text and its flags, such as MF_GRAYED or
    /// MF_CHECKED.
    Command(u32, &'static str, u32),
    Separator,
    /// A submenu: its text and its items.
    Popup(&'static str, &'static [BarItem]),
}

/// A menu bar for a window the system makes itself: each popup a title
/// and its items. The menus belong to the current process, as
/// CreateMenu's would.
pub(crate) fn build_bar(cpu: &mut Cpu, popups: &[(&str, &[BarItem])]) -> u32 {
    let pid = current_pid(cpu);
    let bar = new_menu(user(cpu), 0, pid);
    for &(title, items) in popups {
        let sub = build_popup(cpu, items, pid);
        let text = Some(crate::dosstr::to_bytes(title));
        let info = info_of(MF_POPUP, sub, 1, text);
        insert_item(cpu, bar, NONE, MF_BYPOSITION, &info);
    }
    bar
}

/// The popup menu of `items` for `build_bar`.
fn build_popup(cpu: &mut Cpu, items: &[BarItem], pid: u32) -> u32 {
    let menu = new_menu(user(cpu), MF_POPUP, pid);
    for item in items {
        let info = match *item {
            BarItem::Command(id, text, flags) => {
                info_of(flags, id, 1, Some(crate::dosstr::to_bytes(text)))
            }
            BarItem::Separator => info_of(MF_SEPARATOR, 0, 1, None),
            BarItem::Popup(text, items) => {
                let sub = build_popup(cpu, items, pid);
                info_of(MF_POPUP, sub, 1, Some(crate::dosstr::to_bytes(text)))
            }
        };
        insert_item(cpu, menu, NONE, MF_BYPOSITION, &info);
    }
    menu
}

/// DestroyMenu(hmenu): with its submenus.
pub fn destroy_menu(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let state = user(cpu);
    if get(state, args[0]).is_none() {
        set_error(cpu, ERROR_INVALID_MENU_HANDLE);
        return Some(FALSE);
    }
    free(state, args[0], 0);
    Some(TRUE)
}

pub fn is_menu(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if get(user(cpu), args[0]).is_none() {
        set_error(cpu, ERROR_INVALID_MENU_HANDLE);
        return Some(FALSE);
    }
    Some(TRUE)
}

/// LoadMenuA(instance, name).
pub fn load_menu(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (at, _) = match kernel32::resource_data(cpu, args[0], RT_MENU, args[1])? {
        Ok(found) => found,
        Err(_) => {
            set_error(cpu, ERROR_RESOURCE_NAME_NOT_FOUND);
            return Some(0);
        }
    };
    let h = parse_template(cpu, at)?;
    crate::win16::menu_loaded(cpu, args[0], args[1], h);
    Some(h)
}

/// LoadMenuIndirectA(template): a MENU or MENUEX template, whose strings
/// are UTF-16 in either case.
pub fn load_menu_indirect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    parse_template(cpu, args[0])
}

/// Give the owner-drawn items of the menu `h`, which a template was just
/// loaded into, the item data `data`: one for each of the template's items,
/// in their order there.
pub fn set_template_data(cpu: &mut Cpu, h: u32, data: &[u32]) {
    fn fill(state: &mut State, h: u32, data: &mut std::slice::Iter<u32>) {
        let count = get(state, h).map_or(0, |m| m.items.len());
        for i in 0..count {
            let (Some(it), Some(&d)) = (item_mut(state, (h, i)), data.next()) else {
                return;
            };
            if it.kind & MF_OWNERDRAW != 0 {
                it.data = d;
            }
            if it.kind & MF_POPUP != 0 {
                let sub = it.submenu;
                fill(state, sub, data);
            }
        }
    }
    fill(user(cpu), h, &mut data.iter());
}

/// The id, the type and state flags, the text and the data of each item of
/// the menu `h` and its submenus, a popup's items after it.
#[cfg(test)]
pub fn items_of(cpu: &mut Cpu, h: u32) -> Vec<(u32, u32, Option<Vec<u8>>, u32)> {
    let items = get(user(cpu), h).map(|m| m.items.clone()).unwrap_or_default();
    let mut all = Vec::new();
    for it in items {
        all.push((it.id, it.kind | it.state, it.text.clone(), it.data));
        if it.kind & MF_POPUP != 0 {
            all.extend(items_of(cpu, it.submenu));
        }
    }
    all
}

/// The type a template's item gets for the type `kind` it has there: with
/// MF_BITMAP, Windows 98 SE makes it one with text and the bit 4000h
/// (fixtures/probe-menu-template-data).
fn template_kind(kind: u32) -> u32 {
    if kind & MF_BITMAP != 0 {
        kind & !MF_BITMAP | MF_RIGHTJUSTIFY
    } else {
        kind
    }
}

fn parse_template(cpu: &mut Cpu, at: u32) -> Option<u32> {
    let version = cpu.bus.guest_read_16(at);
    let offset = cpu.bus.guest_read_16(at + 2) as u32;
    if cpu.bus.guest_faulted() {
        return None;
    }
    if version > 1 {
        return Some(0);
    }
    let pid = current_pid(cpu);
    let h = new_menu(user(cpu), 0, pid);
    if h == 0 {
        return Some(0);
    }
    let p = at + 4 + offset;
    let parsed = if version == 0 {
        parse_items(cpu, p, h, 0)
    } else {
        parse_items_ex(cpu, p, h, 0)
    };
    if cpu.bus.guest_faulted() {
        free(user(cpu), h, 0);
        return None;
    }
    if parsed.is_none() {
        free(user(cpu), h, 0);
        return Some(0);
    }
    Some(h)
}

/// The UTF-16 string at `p`, in the ANSI code page, and what follows it.
fn read_wide(cpu: &mut Cpu, p: u32) -> (Vec<u8>, u32) {
    let mut units = Vec::new();
    let mut p = p;
    for _ in 0..0x1000 {
        let c = cpu.bus.guest_read_16(p);
        p += 2;
        if c == 0 || cpu.bus.guest_faulted() {
            break;
        }
        units.push(c);
    }
    (nls::ansi(cpu).encode(&units), p)
}

/// The items of a MENU template at `p` into `h`: where they end.
fn parse_items(cpu: &mut Cpu, p: u32, h: u32, depth: u32) -> Option<u32> {
    let mut p = p;
    for _ in 0..0x1000 {
        let mut flags = cpu.bus.guest_read_16(p) as u32;
        p += 2;
        let end = flags & MF_END != 0;
        flags = template_kind(flags & !MF_END);
        let mut id = 0;
        if flags & MF_POPUP == 0 {
            id = cpu.bus.guest_read_16(p) as u32;
            p += 2;
        }
        let (text, next) = read_wide(cpu, p);
        p = next;
        if cpu.bus.guest_faulted() {
            return None;
        }
        let info = if flags & MF_POPUP != 0 {
            if depth >= MAX_DEPTH {
                return None;
            }
            let pid = current_pid(cpu);
            let sub = new_menu(user(cpu), MF_POPUP, pid);
            if sub == 0 {
                return None;
            }
            match parse_items(cpu, p, sub, depth + 1) {
                Some(next) => p = next,
                None => {
                    free(user(cpu), sub, 0);
                    return None;
                }
            }
            info_of(flags, sub, !text.is_empty() as u32, is_string(flags).then_some(text))
        } else if flags & MF_OWNERDRAW != 0 {
            // Without a text too, and a separator is the owner's to draw as
            // well. The data on Windows 98 SE is a 16:16 pointer to the text
            // in USER's own copy, which a 32-bit program can't use: 1 stands
            // for it (`set_template_data` gives a 16-bit program its own).
            info_of(flags, id, !text.is_empty() as u32, None)
        } else if flags & MF_SEPARATOR != 0 || text.is_empty() {
            info_of(MF_SEPARATOR, id, 0, None)
        } else {
            info_of(flags, id, 1, is_string(flags).then_some(text))
        };
        insert_item(cpu, h, NONE, MF_BYPOSITION, &info);
        if end {
            return Some(p);
        }
    }
    None
}

/// The items of a MENUEX template at `p` into `h`: where they end.
fn parse_items_ex(cpu: &mut Cpu, p: u32, h: u32, depth: u32) -> Option<u32> {
    let mut p = p;
    for _ in 0..0x1000 {
        let w = read_words(cpu, p, 3);
        let resinfo = cpu.bus.guest_read_16(p + 12) as u32;
        // The text is aligned to a word, what follows to a doubleword.
        p = (p + 14 + 1) & !1;
        let (text, next) = read_wide(cpu, p);
        p = (next + 3) & !3;
        if cpu.bus.guest_faulted() {
            return None;
        }
        let mut info = Info {
            mask: MIIM_STATE | MIIM_ID | MIIM_FTYPE,
            kind: template_kind(w[0]),
            state: w[1],
            id: w[2],
            ..Info::default()
        };
        if info.kind & MF_OWNERDRAW != 0 {
            info.mask |= MIIM_DATA;
            info.data = !text.is_empty() as u32;
        }
        if resinfo & 1 != 0 {
            let help_id = cpu.bus.guest_read_32(p);
            p += 4;
            if depth >= MAX_DEPTH {
                return None;
            }
            let pid = current_pid(cpu);
            let sub = new_menu(user(cpu), MF_POPUP, pid);
            if sub == 0 {
                return None;
            }
            if let Some(m) = get_mut(user(cpu), sub) {
                m.help_id = help_id;
            }
            match parse_items_ex(cpu, p, sub, depth + 1) {
                Some(next) => p = next,
                None => {
                    free(user(cpu), sub, 0);
                    return None;
                }
            }
            info.mask |= MIIM_SUBMENU;
            info.submenu = sub;
        } else if text.is_empty() && info.kind & MF_OWNERDRAW == 0 {
            info.kind |= MF_SEPARATOR;
        }
        if info.kind & MF_SEPARATOR != 0 {
            info.state |= MF_GRAYED | MF_DISABLED;
        }
        if is_string(info.kind) {
            info.mask |= MIIM_STRING;
            info.text = Some(text);
        }
        insert_item(cpu, h, NONE, MF_BYPOSITION, &info);
        if resinfo & MF_END != 0 {
            return Some(p);
        }
    }
    None
}

// Changing menus.

/// InsertMenuA(hmenu, position, flags, id, item).
pub fn insert_menu(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (h, pos, flags, id, raw) = (args[0], args[1], args[2], args[3], args[4]);
    let info = info_from(cpu, flags, id, raw)?;
    Some(insert_item(cpu, h, pos, flags, &info))
}

/// AppendMenuA(hmenu, flags, id, item).
pub fn append_menu(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (h, flags, id, raw) = (args[0], args[1], args[2], args[3]);
    insert_menu(cpu, &[h, NONE, flags | MF_BYPOSITION, id, raw])
}

/// ModifyMenuA(hmenu, position, flags, id, item).
pub fn modify_menu(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (h, pos, flags, id, raw) = (args[0], args[1], args[2], args[3], args[4]);
    let info = info_from(cpu, flags, id, raw)?;
    let Some(at) = lookup(cpu, h, pos, flags) else {
        // Word 95 changes the task list item, which isn't there.
        return Some((pos == SC_TASKLIST && flags & MF_BYPOSITION == 0) as u32);
    };
    match set_info(user(cpu), at, &info) {
        Ok(()) => Some(TRUE),
        Err(e) => {
            set_error(cpu, e);
            Some(FALSE)
        }
    }
}

/// RemoveMenu(hmenu, position, flags): the item goes, its submenu stays.
pub fn remove_menu(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = lookup(cpu, args[0], args[1], args[2]) else {
        return Some(FALSE);
    };
    remove_at(user(cpu), at);
    Some(TRUE)
}

/// DeleteMenu(hmenu, position, flags): the item goes with its submenu.
pub fn delete_menu(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = lookup(cpu, args[0], args[1], args[2]) else {
        return Some(FALSE);
    };
    let state = user(cpu);
    if let Some(it) = remove_at(state, at)
        && it.kind & MF_POPUP != 0
    {
        free(state, it.submenu, 0);
    }
    Some(TRUE)
}

/// InsertMenuItemA(hmenu, item, by_position, info).
pub fn insert_menu_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (h, pos, by_position) = (args[0], args[1], args[2]);
    let info = match read_info(cpu, args[3])? {
        Ok(info) => info,
        Err(e) => {
            set_error(cpu, e);
            return Some(FALSE);
        }
    };
    let flags = if by_position != 0 { MF_BYPOSITION } else { 0 };
    let state = user(cpu);
    let Some(at) = insert_at(state, h, pos, flags) else {
        set_error(cpu, ERROR_INVALID_MENU_HANDLE);
        return Some(FALSE);
    };
    match set_info(state, at, &info) {
        Ok(()) => Some(TRUE),
        Err(e) => {
            set_error(cpu, e);
            Some(FALSE)
        }
    }
}

/// SetMenuItemInfoA(hmenu, item, by_position, info).
pub fn set_menu_item_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (h, pos, by_position) = (args[0], args[1], args[2]);
    let info = match read_info(cpu, args[3])? {
        Ok(info) => info,
        Err(e) => {
            set_error(cpu, e);
            return Some(FALSE);
        }
    };
    let flags = if by_position != 0 { MF_BYPOSITION } else { 0 };
    let Some(at) = lookup(cpu, h, pos, flags) else {
        set_error(cpu, ERROR_MENU_ITEM_NOT_FOUND);
        return Some(FALSE);
    };
    match set_info(user(cpu), at, &info) {
        Ok(()) => Some(TRUE),
        Err(e) => {
            set_error(cpu, e);
            Some(FALSE)
        }
    }
}

/// GetMenuItemInfoA(hmenu, item, by_position, info): what fMask asks
/// for, as Windows 95 gives it (hSubMenu is left as it is without
/// MIIM_SUBMENU).
pub fn get_menu_item_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (h, pos, by_position, at) = (args[0], args[1], args[2], args[3]);
    let size = cpu.bus.guest_read_32(at);
    if cpu.bus.guest_faulted() {
        return None;
    }
    if size != MII_SIZE && size != MII_SIZE_95 {
        set_error(cpu, ERROR_INVALID_PARAMETER);
        return Some(FALSE);
    }
    let flags = if by_position != 0 { MF_BYPOSITION } else { 0 };
    let Some(found) = lookup(cpu, h, pos, flags) else {
        set_error(cpu, ERROR_MENU_ITEM_NOT_FOUND);
        return Some(FALSE);
    };
    let it = item(user(cpu), found).cloned().unwrap_or_default();
    let mut w = read_words(cpu, at, size as usize / 4);
    let mask = w[1];
    if mask & MIIM_TYPE != 0 {
        w[2] = it.kind & TYPE_MASK;
        if it.bitmap != 0 {
            w[2] |= MFT_BITMAP;
        }
        if w[2] & MFT_BITMAP != 0 {
            w[9] = it.bitmap;
            w[10] = 0;
        }
    }
    if mask & (MIIM_TYPE | MIIM_STRING) != 0 {
        let (buffer, cch) = (w[9], w[10]);
        match &it.text {
            None => {
                if buffer != 0 && cch != 0 {
                    w[10] = 0;
                    cpu.bus.guest_write_bytes(buffer, &[0]);
                }
            }
            Some(text) => {
                let len = text.len() as u32;
                if buffer != 0 && cch != 0 {
                    super::copy_out(cpu, buffer, cch, text);
                    w[10] = if cch <= len + 1 { cch - 1 } else { len };
                } else {
                    w[10] = len;
                }
            }
        }
    }
    if mask & MIIM_FTYPE != 0 {
        w[2] = it.kind & TYPE_MASK;
    }
    if mask & MIIM_BITMAP != 0 && w.len() > 11 {
        w[11] = it.bitmap;
    }
    if mask & MIIM_STATE != 0 {
        w[3] = it.state & STATE_MASK;
    }
    if mask & MIIM_ID != 0 {
        w[4] = it.id;
    }
    if mask & MIIM_SUBMENU != 0 {
        w[5] = it.submenu;
    }
    if mask & MIIM_CHECKMARKS != 0 {
        w[6] = it.checked;
        w[7] = it.unchecked;
    }
    if mask & MIIM_DATA != 0 {
        w[8] = it.data;
    }
    write_words(cpu, at, &w);
    Some(TRUE)
}

/// EnableMenuItem(hmenu, item, flags): the item's MF_GRAYED and
/// MF_DISABLED before, or -1 when there is no such item.
pub fn enable_menu_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (h, pos, flags) = (args[0], args[1], args[2]);
    let Some(at) = lookup(cpu, h, pos, flags) else {
        return Some(NONE);
    };
    let it = item_mut(user(cpu), at).unwrap();
    let old = it.state & (MF_GRAYED | MF_DISABLED);
    it.state ^= (old ^ flags) & (MF_GRAYED | MF_DISABLED);
    Some(old)
}

/// CheckMenuItem(hmenu, item, flags): MF_CHECKED as it was, or -1.
pub fn check_menu_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (h, pos, flags) = (args[0], args[1], args[2]);
    let Some(at) = lookup(cpu, h, pos, flags) else {
        return Some(NONE);
    };
    let it = item_mut(user(cpu), at).unwrap();
    let old = it.state & MF_CHECKED;
    if flags & MF_CHECKED != 0 {
        it.state |= MF_CHECKED;
    } else {
        it.state &= !MF_CHECKED;
    }
    Some(old)
}

/// CheckMenuRadioItem(hmenu, first, last, check, flags): `check` gets a
/// radio check and the others of the range in the same menu none.
/// Whether `check` was found.
pub fn check_menu_radio_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (h, first, last, check, flags) = (args[0], args[1], args[2], args[3], args[4]);
    let state = user(cpu);
    if get(state, h).is_none() {
        set_error(cpu, ERROR_INVALID_MENU_HANDLE);
        return Some(FALSE);
    }
    let by_position = flags & MF_BYPOSITION != 0;
    let mut first_menu = None;
    let mut done = false;
    for i in (first as u64..=last as u64).take(0x1_0000) {
        let i = i as u32;
        let Some(at) = find(state, h, i, by_position) else {
            continue;
        };
        match first_menu {
            None => first_menu = Some(at.0),
            Some(m) if m != at.0 => continue,
            _ => {}
        }
        let it = item_mut(state, at).unwrap();
        if it.kind == MFT_SEPARATOR {
            continue;
        }
        if i == check {
            it.kind |= MFT_RADIOCHECK;
            it.state |= MFS_CHECKED;
            done = true;
        } else {
            it.state &= !MFS_CHECKED;
        }
    }
    Some(done as u32)
}

/// SetMenuDefaultItem(hmenu, item, by_position): -1 for none.
pub fn set_menu_default_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (h, pos, by_position) = (args[0], args[1], args[2]);
    let Some(m) = get_mut(user(cpu), h) else {
        set_error(cpu, ERROR_INVALID_MENU_HANDLE);
        return Some(FALSE);
    };
    for it in m.items.iter_mut() {
        it.state &= !MFS_DEFAULT;
    }
    if pos == NONE {
        return Some(TRUE);
    }
    let found = if by_position != 0 {
        m.items.get_mut(pos as usize)
    } else {
        m.items.iter_mut().find(|it| it.id == pos)
    };
    match found {
        Some(it) => {
            it.state |= MFS_DEFAULT;
            Some(TRUE)
        }
        None => Some(FALSE),
    }
}

/// GetMenuDefaultItem(hmenu, by_position, flags): the default item's
/// place or id, or -1.
pub fn get_menu_default_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (h, by_position, flags) = (args[0], args[1], args[2]);
    if get(user(cpu), h).is_none() {
        set_error(cpu, ERROR_INVALID_MENU_HANDLE);
        return Some(NONE);
    }
    Some(default_item(user(cpu), h, by_position != 0, flags, 0))
}

fn default_item(state: &State, h: u32, by_position: bool, flags: u32, depth: u32) -> u32 {
    let Some(m) = get(state, h) else {
        return NONE;
    };
    let Some(i) = m.items.iter().position(|it| it.state & MFS_DEFAULT != 0) else {
        return NONE;
    };
    let it = &m.items[i];
    if flags & GMDI_USEDISABLED == 0 && it.state & (MF_GRAYED | MF_DISABLED) != 0 {
        return NONE;
    }
    if it.kind & MF_POPUP != 0 && flags & GMDI_GOINTOPOPUPS != 0 && depth < MAX_DEPTH {
        let found = default_item(state, it.submenu, by_position, flags, depth + 1);
        if found != NONE {
            return found;
        }
    }
    if by_position { i as u32 } else { it.id }
}

// Reading menus.

pub fn get_menu_item_count(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match get(user(cpu), args[0]) {
        Some(m) => Some(m.items.len() as u32),
        None => {
            set_error(cpu, ERROR_INVALID_MENU_HANDLE);
            Some(NONE)
        }
    }
}

/// GetMenuItemID(hmenu, position): -1 for a popup item.
pub fn get_menu_item_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = lookup(cpu, args[0], args[1], MF_BYPOSITION) else {
        return Some(NONE);
    };
    let it = item(user(cpu), at).unwrap();
    Some(if it.kind & MF_POPUP != 0 { NONE } else { it.id })
}

/// GetMenuState(hmenu, item, flags): the type and state; for a popup
/// item, its submenu's count of items in the high byte.
pub fn get_menu_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = lookup(cpu, args[0], args[1], args[2]) else {
        return Some(NONE);
    };
    let state = user(cpu);
    let it = item(state, at).unwrap();
    if it.kind & MF_POPUP != 0 {
        return Some(match get(state, it.submenu) {
            Some(sub) => (sub.items.len() as u32) << 8 | ((it.state | it.kind) & 0xFF),
            None => NONE,
        });
    }
    Some(it.kind | it.state)
}

/// GetMenuStringA(hmenu, item, buffer, size, flags): the length of what
/// it copied, or of the text without a buffer.
pub fn get_menu_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (h, pos, buffer, size, flags) = (args[0], args[1], args[2], args[3], args[4]);
    if buffer != 0 && size != 0 {
        cpu.bus.guest_write_bytes(buffer, &[0]);
    }
    let Some(at) = lookup(cpu, h, pos, flags) else {
        set_error(cpu, ERROR_MENU_ITEM_NOT_FOUND);
        return Some(0);
    };
    let Some(text) = item(user(cpu), at).and_then(|it| it.text.clone()) else {
        return Some(0);
    };
    if buffer == 0 || size == 0 {
        return Some(text.len() as u32);
    }
    Some(super::copy_out(cpu, buffer, size, &text))
}

/// GetSubMenu(hmenu, position).
pub fn get_sub_menu(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(at) = lookup(cpu, args[0], args[1], MF_BYPOSITION) else {
        return Some(0);
    };
    let it = item(user(cpu), at).unwrap();
    Some(if it.kind & MF_POPUP != 0 {
        it.submenu
    } else {
        0
    })
}

pub fn get_menu_check_mark_dimensions(_cpu: &mut Cpu, _args: &[u32]) -> Option<u32> {
    Some(make_long(metric(71), metric(72)))
}

/// GetMenuItemRect(hwnd, hmenu, position, rect): on the screen.
pub fn get_menu_item_rect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, h, pos, at) = (args[0], args[1], args[2], args[3]);
    if at == 0 {
        return Some(FALSE);
    }
    let Some(found) = find(user(cpu), h, pos, true) else {
        return Some(FALSE);
    };
    let owner = bar_window(user(cpu), found.0, hwnd);
    if unmeasured_bar(user(cpu), owner) {
        let vars = vec![K_ITEM_RECT, owner, 0, 0, 0, hwnd, h, pos, at];
        return task::start(cpu, TASK_MENU, vars, DRAW_SIZE);
    }
    Some(item_rect(cpu, hwnd, found, at))
}

/// The window whose menu bar is the menu `h`: `hwnd`, or the one the menu
/// was set on or laid out for last, or 0. A menu given to CreateWindowEx
/// isn't known by its window until then, and several windows can have the
/// same one.
fn bar_window(state: &State, h: u32, hwnd: u32) -> u32 {
    let owner = get(state, h).map_or(0, |m| m.hwnd);
    let has = |&w: &u32| w != 0 && bar_menu(state, w) == h;
    [hwnd, owner].into_iter().find(has).unwrap_or(0)
}

/// GetMenuItemRect of the item `found`, its menu bar measured: whether the
/// rectangle was written to `at`.
fn item_rect(cpu: &mut Cpu, hwnd: u32, found: (u32, usize), at: u32) -> u32 {
    let bar = bar_window(user(cpu), found.0, hwnd);
    if bar != 0 {
        layout_bar_now(cpu, bar);
    }
    let state = user(cpu);
    let owner = get(state, found.0).map_or(0, |m| m.hwnd);
    let window = if hwnd != 0 { hwnd } else { owner };
    if window == 0 || !state.is_window(window) {
        return FALSE;
    }
    let r = item(state, found).map_or(Rect::default(), |it| it.rect);
    let (x, y) = state.window_origin(window);
    r.offset(x, y).write(cpu, at);
    TRUE
}

/// MenuItemFromPoint(hwnd, hmenu, point): the item at the point on the
/// screen, or -1.
pub fn menu_item_from_point(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, h, x, y) = (args[0], args[1], args[2] as i32, args[3] as i32);
    let state = user(cpu);
    let Some(m) = get(state, h) else {
        set_error(cpu, ERROR_INVALID_MENU_HANDLE);
        return Some(NONE);
    };
    let window = if m.hwnd != 0 { m.hwnd } else { hwnd };
    if !state.is_window(window) {
        return Some(NONE);
    }
    let (wx, wy) = state.window_origin(window);
    Some(item_at(state, h, x - wx, y - wy).unwrap_or(NONE))
}

/// The item of `h` at (`x`, `y`) where it was laid out.
fn item_at(state: &State, h: u32, x: i32, y: i32) -> Option<u32> {
    get(state, h)?
        .items
        .iter()
        .position(|it| it.rect.contains(x, y))
        .map(|i| i as u32)
}

// Windows' menus.

/// Whether WM_NCCALCSIZE gives `hwnd` room for a menu bar: a window
/// that isn't a child, whose menu has an item. A menu with none takes no
/// room, as on Windows 98 SE, where SetMenu of an empty menu leaves the
/// client area as it was, AppendMenu and DrawMenuBar then make it
/// SM_CYMENU shorter, and DeleteMenu of the item and DrawMenuBar give the
/// room back (fixtures/probe-empty-menu-bar). Demise's Visual Basic 6
/// main window has such a menu.
pub fn shows_bar(state: &State, hwnd: u32) -> bool {
    get(state, bar_menu(state, hwnd)).is_some_and(|m| !m.items.is_empty())
}

/// Whether `hwnd` has a menu bar now, to paint and to hit: a menu, and
/// the room for its bar that the frame was last computed with. Between
/// AppendMenu or DeleteMenu and the next DrawMenuBar the frame stays as
/// it was on Windows 98 SE: the item appended to an empty menu has no
/// bar yet, and the bar of a menu whose last item is deleted is still
/// there, HTMENU in WM_NCHITTEST (fixtures/probe-empty-menu-bar).
pub fn has_bar(state: &State, hwnd: u32) -> bool {
    bar_menu(state, hwnd) != 0 && super::window::has_bar_room(state, hwnd)
}

/// The menu bar of `hwnd`, if it has one.
fn bar_menu(state: &State, hwnd: u32) -> u32 {
    state
        .window(hwnd)
        .filter(|w| !super::window::is_child_style(w.style) && get(state, w.id).is_some())
        .map_or(0, |w| w.id)
}

/// The frame and caption around a window's menu bar: the rectangle
/// AdjustWindowRectEx puts around an empty one, without the client
/// edges.
fn frame(w: &Window) -> Rect {
    let ex = w.ex_style & !(WS_EX_CLIENTEDGE | WS_EX_STATICEDGE);
    super::window::adjust(Rect::default(), w.style, ex, false)
}

/// How high the menu bar of `hwnd` is: the room WM_NCCALCSIZE last made
/// for it, or SM_CYMENU before the first time.
pub fn bar_height(state: &State, hwnd: u32) -> i32 {
    state.window(hwnd).map_or(0, |w| w.bar.0).max(metric(15))
}

/// Lay out the menu bar of `hwnd` for a window `width` wide, as
/// WM_NCCALCSIZE makes room for it: the bar's height, 0 when it takes no
/// room.
pub fn fit_bar(cpu: &mut Cpu, hwnd: u32, width: i32) -> i32 {
    let state = user(cpu);
    if !shows_bar(state, hwnd) {
        return 0;
    }
    let h = bar_menu(state, hwnd);
    let Some(rect) = state.window(hwnd).map(|w| bar_place(w, width)) else {
        return 0;
    };
    let Some(mem) = gdi32::dc::create_compatible_dc(cpu, &[0]).filter(|&d| d != 0) else {
        return metric(15);
    };
    let height = with_font(cpu, mem, |cpu| layout_bar(cpu, h, hwnd, mem, rect));
    gdi32::dc::delete_dc(cpu, &[mem]);
    if let Some(w) = user(cpu).window_mut(hwnd) {
        w.bar = super::window::BarRoom(height);
    }
    height
}

/// The first row of the menu bar of `w`, its window `width` wide, in the
/// window's coordinates.
fn bar_place(w: &Window, width: i32) -> Rect {
    let o = frame(w);
    Rect::new(-o.left, -o.top, width - o.right, -o.top + metric(15))
}

/// Where the menu bar of `hwnd` is, in its window's coordinates.
fn bar_rect(state: &State, hwnd: u32) -> Option<Rect> {
    let w = state.window(hwnd)?;
    if w.style & WS_MINIMIZE != 0 || !has_bar(state, hwnd) {
        return None;
    }
    let mut r = bar_place(w, w.rect.width());
    r.bottom = r.top + bar_height(state, hwnd);
    Some(r)
}

/// The title of the menu bar of `hwnd` at the point (`x`, `y`) on the
/// screen: None when it isn't on the bar, Some(None) past the titles.
fn title_at(state: &State, hwnd: u32, (x, y): (i32, i32)) -> Option<Option<u32>> {
    let (wx, wy) = state.window_origin(hwnd);
    let (x, y) = (x - wx, y - wy);
    let on_bar = bar_rect(state, hwnd).is_some_and(|r| r.contains(x, y));
    on_bar.then(|| item_at(state, bar_menu(state, hwnd), x, y))
}

/// The system menu button of `hwnd` on the screen.
fn sys_button(state: &State, hwnd: u32) -> Option<Rect> {
    let w = state.window(hwnd)?;
    let o = frame(w);
    let cap = if w.ex_style & WS_EX_TOOLWINDOW != 0 {
        metric(51)
    } else {
        metric(4)
    };
    let (x, y) = state.window_origin(hwnd);
    Some(Rect::new(
        x - o.left,
        y - o.top - cap,
        x - o.left + cap,
        y - o.top,
    ))
}

/// GetMenu(hwnd).
pub fn get_menu(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match user(cpu).window(args[0]) {
        Some(w) => Some(w.id),
        None => {
            set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
            Some(0)
        }
    }
}

/// SetMenu(hwnd, hmenu): the window's frame is worked out again for it.
pub fn set_menu(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, h) = (args[0], args[1]);
    let state = user(cpu);
    if h != 0 && get(state, h).is_none() {
        set_error(cpu, ERROR_INVALID_MENU_HANDLE);
        return Some(FALSE);
    }
    let Some(w) = state.window(hwnd) else {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    };
    if w.style & (WS_CHILD | WS_POPUP) == WS_CHILD {
        set_error(cpu, ERROR_CHILD_WINDOW_MENU);
        return Some(FALSE);
    }
    if let Some(m) = get_mut(state, h) {
        m.hwnd = hwnd;
    }
    if let Some(w) = state.window_mut(hwnd) {
        w.id = h;
    }
    task::start(cpu, TASK_MENU, vec![K_SET_POS, hwnd], 0)
}

/// DrawMenuBar(hwnd).
pub fn draw_menu_bar(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hwnd = args[0];
    let state = user(cpu);
    let Some(w) = state.window(hwnd) else {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    };
    if w.style & (WS_CHILD | WS_POPUP) == WS_CHILD {
        return Some(TRUE);
    }
    let h = bar_menu(state, hwnd);
    let Some(m) = get_mut(state, h) else {
        return Some(TRUE);
    };
    m.hwnd = hwnd;
    task::start(cpu, TASK_MENU, vec![K_SET_POS, hwnd], 0)
}

/// GetSystemMenu(hwnd, revert): the popup of the window's system menu,
/// made when first asked for; `revert` puts back the standard one and
/// returns 0.
pub fn get_system_menu(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, revert) = (args[0], args[1] != 0);
    if hwnd == DESKTOP {
        return Some(0);
    }
    let state = user(cpu);
    let Some(w) = state.window(hwnd) else {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(0);
    };
    if revert {
        // Without a menu of its own, the window has Windows' already, and
        // tracking of it goes on (fixtures/probe-menu-bar-rebuilt). The
        // new menu gets other handles than the one that goes.
        let old = w.sysmenu;
        if get(state, old).is_some_and(|m| m.flags & COPIED != 0) {
            if let Some(w) = state.window_mut(hwnd) {
                w.sysmenu = 0;
            }
            system_bar(cpu, hwnd);
            free(user(cpu), old, 0);
        }
        return Some(0);
    }
    let bar = system_bar(cpu, hwnd);
    let popup = get_mut(user(cpu), bar).and_then(|m| {
        m.flags |= COPIED;
        m.items.first().map(|it| it.submenu)
    });
    Some(popup.unwrap_or(0))
}

/// The system menu of `hwnd`, a menu bar of one popup item, made when
/// first asked for: 0 for a window without WS_SYSMENU.
fn system_bar(cpu: &mut Cpu, hwnd: u32) -> u32 {
    let state = user(cpu);
    let Some(w) = state.window(hwnd) else {
        return 0;
    };
    if w.sysmenu != 0 && get(state, w.sysmenu).is_some() {
        return w.sysmenu;
    }
    if w.style & WS_SYSMENU == 0 {
        return 0;
    }
    let pid = w.pid;
    let no_close = super::class::style_of(state, hwnd) & super::class::CS_NOCLOSE != 0;
    let popup = new_menu(state, MF_POPUP | MF_SYSMENU, pid);
    if popup == 0 {
        return 0;
    }
    let mut items = Vec::new();
    for (id, label) in [
        (SC_RESTORE, &b"&Restore"[..]),
        (SC_MOVE, b"&Move"),
        (SC_SIZE, b"&Size"),
        (SC_MINIMIZE, b"Mi&nimize"),
        (SC_MAXIMIZE, b"Ma&ximize"),
    ] {
        items.push(Item {
            id,
            text: Some(label.to_vec()),
            ..Item::default()
        });
    }
    items.push(Item {
        kind: MF_SEPARATOR,
        state: MF_GRAYED | MF_DISABLED,
        ..Item::default()
    });
    if !no_close {
        items.push(Item {
            id: SC_CLOSE,
            state: MFS_DEFAULT,
            text: Some(b"&Close\tAlt+F4".to_vec()),
            ..Item::default()
        });
    }
    get_mut(state, popup).unwrap().items = items;
    let bar = new_menu(state, MF_SYSMENU, pid);
    if bar == 0 {
        free(state, popup, 0);
        return 0;
    }
    let m = get_mut(state, bar).unwrap();
    m.hwnd = hwnd;
    m.items.push(Item {
        kind: MF_SYSMENU | MF_POPUP,
        submenu: popup,
        ..Item::default()
    });
    if let Some(w) = state.window_mut(hwnd) {
        w.sysmenu = bar;
    }
    bar
}

/// Gray the items of a system menu the window's style has no use for,
/// before it shows.
fn init_sys_popup(cpu: &mut Cpu, h: u32, hwnd: u32) {
    let state = user(cpu);
    let Some(w) = state.window(hwnd) else {
        return;
    };
    let style = w.style;
    let no_close = super::class::style_of(state, hwnd) & super::class::CS_NOCLOSE != 0;
    let sized = style & (WS_MAXIMIZE | WS_MINIMIZE) != 0;
    let grays = [
        (SC_SIZE, style & WS_THICKFRAME == 0 || sized),
        (SC_MOVE, style & WS_MAXIMIZE != 0),
        (
            SC_MINIMIZE,
            style & WS_MINIMIZEBOX == 0 || style & WS_MINIMIZE != 0,
        ),
        (
            SC_MAXIMIZE,
            style & WS_MAXIMIZEBOX == 0 || style & WS_MAXIMIZE != 0,
        ),
        (SC_RESTORE, !sized),
    ];
    for (cmd, gray) in grays {
        if let Some(at) = find(state, h, cmd, false) {
            let it = item_mut(state, at).unwrap();
            it.state &= !(MF_GRAYED | MF_DISABLED);
            if gray {
                it.state |= MF_GRAYED;
            }
        }
    }
    if no_close && let Some(at) = find(state, h, SC_CLOSE, false) {
        let it = item_mut(state, at).unwrap();
        it.state = (it.state & !MF_DISABLED) | MF_GRAYED;
    }
}

// Laying out and drawing.

/// Run `f` with the menu font on `hdc`, drawing text without a
/// background. The menu font is the one SPI_GETNONCLIENTMETRICS gives:
/// 8-point MS Sans Serif, regular.
fn with_font<T>(cpu: &mut Cpu, hdc: u32, f: impl FnOnce(&mut Cpu) -> T) -> T {
    let log = super::sysparams::sans_serif(cpu, false);
    let font = gdi32::add(
        cpu,
        gdi32::Kind::Font {
            font: gdi32::Font { log },
        },
    );
    let saved = gdi32::dc::with(cpu, hdc, |d| {
        let old = (d.attrs.font, d.attrs.text_color, d.attrs.bk_mode);
        d.attrs.font = font;
        d.attrs.bk_mode = TRANSPARENT;
        old
    });
    let result = f(cpu);
    if let Some(old) = saved {
        gdi32::dc::with(cpu, hdc, |d| {
            d.attrs.font = old.0;
            d.attrs.text_color = old.1;
            d.attrs.bk_mode = old.2;
        });
    }
    gdi32::delete_object(cpu, &[font]);
    result
}

/// The width and height of a line of `text`, without its prefixes.
fn text_size(cpu: &mut Cpu, hdc: u32, text: &[u8]) -> (i32, i32) {
    let mut r = Rect::default();
    let flags = text::DT_SINGLELINE | text::DT_CALCRECT;
    let h = text::draw_text_bytes(cpu, hdc, text, &mut r, flags);
    (r.width(), h)
}

/// An item's text before its tab, and after it.
fn split_tab(text: &[u8]) -> (&[u8], Option<&[u8]>) {
    match text.iter().position(|&c| c == b'\t') {
        Some(i) => (&text[..i], Some(&text[i + 1..])),
        None => (text, None),
    }
}

/// What `\a` in a resource script's MENUITEM leaves in an item's text: on
/// a popup menu, what follows ends at the right end of the column that the
/// text before the tabs is in. The item's width counts the whole text, 08h
/// included. On a bar, one at the start of the text isn't shown and doesn't
/// move the item to the right end. So does Windows 98 SE
/// (fixtures/probe-menu-right-text).
const ALIGN_RIGHT: u8 = 8;

/// The parts of a popup item's text before a tab that go to the left and,
/// after an 08h, to the right. One that starts with 08h shows neither.
fn split_right(text: &[u8]) -> (&[u8], Option<&[u8]>) {
    match text.iter().position(|&c| c == ALIGN_RIGHT) {
        Some(0) => (&[], None),
        Some(i) => (&text[..i], Some(&text[i + 1..])),
        None => (text, None),
    }
}

/// The text of a menu bar's item, as the bar shows it.
fn bar_text(text: &[u8]) -> &[u8] {
    text.strip_prefix(&[ALIGN_RIGHT]).unwrap_or(text)
}

/// Whether a bitmap handle is one of HBMMENU_'s, which aren't drawn.
fn is_special_bitmap(b: u32) -> bool {
    b <= 11 || b == NONE
}

fn bitmap_size(cpu: &mut Cpu, b: u32) -> (i32, i32) {
    if is_special_bitmap(b) {
        let size = metric(15) - 4;
        return (size, size);
    }
    gdi32::gdi(cpu)
        .bitmap(b)
        .map_or((0, 0), |b| (b.width, b.height))
}

/// Where a popup item's text starts, from its left. Windows 98 lays out
/// "Save As...\tCtrl+S" in 8-point MS Sans Serif as 22 pixels, the text
/// (49), 8, "Ctrl+S" (28) and 18: an item 125 wide.
fn text_x() -> i32 {
    metric(71) + 9
}

/// The space between a popup item's text and the text after its tab.
const TAB_SPACE: i32 = 8;

/// The space a popup item has after its text, for a submenu's arrow. It is
/// 2 pixels more where no item of the column has text after a tab (Windows
/// 98 SE, fixtures/probe-menu-arrow).
fn arrow_space(tabs: bool) -> i32 {
    metric(71) + if tabs { 5 } else { 7 }
}

/// Draw the arrow of the popup item in `r` that opens a submenu: 4 pixels
/// wide and 7 high whatever the item's height, and cut off where a low
/// owner-drawn item ends (Windows 98 SE, fixtures/probe-menu-arrow).
fn submenu_arrow(cpu: &mut Cpu, hdc: u32, r: Rect, color: u32) {
    let x = r.right - 10;
    let top = r.top + 3 + ((r.height() - 15) / 2).max(0);
    for (i, w) in [1, 2, 3, 4, 3, 2, 1].into_iter().enumerate() {
        let y = top + i as i32;
        if y < r.bottom {
            paint::fill_color(cpu, hdc, Rect::new(x, y, x + w, y + 1), color);
        }
    }
}

/// The space a menu bar item has around its text, as Windows 98 lays
/// it out: "File" in 8-point MS Sans Serif is 16 wide, its item 28.
const BAR_ITEM_SPACE: i32 = 12;

/// The size an item needs: the width of its text before a tab and after
/// it, and its height. A popup item with text is 4 pixels taller than it,
/// 17 on Windows 98. Every item of a menu bar is as high as its row
/// (`layout_bar`), so its height is 0 here.
fn measure(cpu: &mut Cpu, hdc: u32, it: &Item, bar: bool) -> (i32, i32, i32) {
    let fm = font::metrics(cpu, hdc).unwrap_or_default();
    let th = fm.height;
    let line = (th + 4).max(metric(55));
    if it.kind & MF_OWNERDRAW != 0 {
        // A separator is sized this way too, as on Windows 98 SE
        // (fixtures/probe-menu-arrow).
        //
        // Windows 98 adds two of the menu font's average characters to
        // the width the owner asked for, and nothing else: a popup of
        // owner-drawn items asked for 50 and 0 is 62 and 12 wide with
        // MS Sans Serif's 6, checked or with a submenu as well. The
        // average is GdiGetCharDimensions', of the letters, where
        // tmAveCharWidth is 5.
        let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
        let w = font::text_extent(cpu, hdc, letters).map_or(0, |(w, _)| w);
        let chars = (w / 26 + 1) / 2;
        return if bar {
            (it.measured.0.0 + 2 * chars, 0, 0)
        } else {
            (it.measured.0.0 + 2 * chars, 0, it.measured.0.1)
        };
    }
    if it.kind & MF_SEPARATOR != 0 {
        return (0, 0, if bar { 0 } else { metric(55) / 2 });
    }
    if let Some(text) = &it.text {
        if bar {
            let (w, _) = text_size(cpu, hdc, bar_text(text));
            return (w + BAR_ITEM_SPACE, 0, 0);
        }
        let (left, right) = split_tab(text);
        let (lw, lh) = text_size(cpu, hdc, left);
        let rw = right.map_or(0, |r| text_size(cpu, hdc, r).0);
        return (lw, rw, lh.max(th) + 4);
    }
    if it.bitmap != 0 {
        let (bw, bh) = bitmap_size(cpu, it.bitmap);
        return if bar {
            // 51 for a bitmap 50 wide, and SM_CXMENUSIZE for a button of a
            // maximized MDI child (fixtures/probe-menu-bar-rows). A
            // program's own item with such a bitmap is 33 wide on Windows
            // 98 SE (#5497).
            let special = is_special_bitmap(it.bitmap);
            (if special { metric(54) } else { bw + 1 }, 0, 0)
        } else {
            (bw, 0, (bh + 2).max(line))
        };
    }
    (0, 0, line)
}

/// The room an item of a menu bar needs to its right to stay on its row.
const BAR_ROOM: i32 = 10;

/// Lay out the menu bar `h` of `hwnd` from the top of `rect` (window
/// coordinates) of `hdc` on, in as many rows as its items need, as
/// Windows 98 SE does (fixtures/probe-menu-bar-rows): an item starts a new
/// row with MF_MENUBREAK or MF_MENUBARBREAK, or when fewer than `BAR_ROOM`
/// pixels would be left beside it. The items from the first with
/// MF_RIGHTJUSTIFY on go to the right end, each up to the next one,
/// whatever its row, but none to the left of where it was. Each row is one
/// pixel lower than SM_CYMENU, whatever its items ask for. The height of
/// the rows and the line below them.
fn layout_bar(cpu: &mut Cpu, h: u32, hwnd: u32, hdc: u32, rect: Rect) -> i32 {
    let Some(items) = get(user(cpu), h).map(|m| m.items.clone()) else {
        return metric(15);
    };
    let row = metric(15) - 1;
    let mut rects: Vec<Rect> = Vec::with_capacity(items.len());
    let (mut x, mut y) = (rect.left, rect.top);
    let mut right_from = None;
    for (i, it) in items.iter().enumerate() {
        if right_from.is_none() && it.kind & MF_RIGHTJUSTIFY != 0 {
            right_from = Some(i);
        }
        let (w, _, _) = measure(cpu, hdc, it, true);
        let breaks = it.kind & (MF_MENUBREAK | MF_MENUBARBREAK) != 0;
        if x > rect.left && (breaks || x + w + BAR_ROOM > rect.right) {
            x = rect.left;
            y += row;
        }
        rects.push(Rect::new(x, y, x + w, y + row));
        x += w;
    }
    let height = y - rect.top + metric(15);
    if let Some(i) = right_from {
        let mut end = rect.right;
        for r in rects[i..].iter_mut().rev() {
            end -= r.width();
            *r = r.offset((end - r.left).max(0), 0);
        }
    }
    if let Some(m) = get_mut(user(cpu), h) {
        for (it, r) in m.items.iter_mut().zip(rects) {
            it.rect = r;
            it.tab = 0;
        }
        m.width = rect.width();
        m.height = height;
        m.hwnd = hwnd;
    }
    height
}

/// Lay out the menu bar of `hwnd` where it is, measuring on a DC of its
/// own. A bar stays as it was laid out last while one of its owner-drawn
/// items wasn't measured yet: the owner gives that item's size as the
/// window's frame is worked out or painted next, and until then the bar is
/// on the screen as it was. AppendMenuA in WM_INITMENU makes such an item.
fn layout_bar_now(cpu: &mut Cpu, hwnd: u32) {
    let state = user(cpu);
    let h = bar_menu(state, hwnd);
    let Some(rect) = bar_rect(state, hwnd).filter(|_| h != 0) else {
        return;
    };
    if get(state, h).is_some_and(|m| m.width != 0 && m.items.iter().any(unmeasured)) {
        return;
    }
    let Some(mem) = gdi32::dc::create_compatible_dc(cpu, &[0]).filter(|&d| d != 0) else {
        return;
    };
    with_font(cpu, mem, |cpu| layout_bar(cpu, h, hwnd, mem, rect));
    gdi32::dc::delete_dc(cpu, &[mem]);
}

/// Lay out the popup menu `h` in columns, broken at MF_MENUBREAK and
/// MF_MENUBARBREAK: the size of its window.
fn layout_popup(cpu: &mut Cpu, h: u32) -> (i32, i32) {
    let Some(items) = get(user(cpu), h).map(|m| m.items.clone()) else {
        return (0, 0);
    };
    let Some(mem) = gdi32::dc::create_compatible_dc(cpu, &[0]).filter(|&d| d != 0) else {
        return (0, 0);
    };
    let n = items.len();
    let (rects, tabs, size) = with_font(cpu, mem, |cpu| {
        let sizes: Vec<_> = items
            .iter()
            .map(|it| measure(cpu, mem, it, false))
            .collect();
        let mut rects = vec![Rect::default(); n];
        let mut tabs = vec![0; n];
        let mut x = POPUP_BORDER;
        let mut bottom = POPUP_BORDER;
        let mut i = 0;
        while i < n {
            let start = i;
            i += 1;
            while i < n && items[i].kind & (MF_MENUBREAK | MF_MENUBARBREAK) == 0 {
                i += 1;
            }
            // Owner-drawn items alone take the width they measured, without
            // the room the other items have for a check mark and an arrow
            // (fixtures/probe-menu-arrow).
            let drawn = |j: &usize| items[*j].kind & MF_OWNERDRAW != 0;
            let (od, other): (Vec<usize>, Vec<usize>) = (start..i).partition(drawn);
            let separator = |j: &&usize| items[**j].kind & MF_SEPARATOR != 0;
            let texts = other.iter().filter(|j| !separator(j));
            let right = other.iter().map(|&j| sizes[j].1).max().unwrap_or(0);
            let gap = if right > 0 { TAB_SPACE + right } else { 0 };
            let owner = od.iter().map(|&j| sizes[j].0).max().unwrap_or(0);
            // Among other items, a separator too, it counts as a text that
            // ends a pixel before it does: the texts after a tab and the
            // arrow come after it.
            let drawn = (!od.is_empty()).then(|| owner - 1 - text_x());
            let left = texts.map(|&j| sizes[j].0).chain(drawn).max().unwrap_or(0);
            let width = if other.is_empty() {
                owner
            } else {
                text_x() + left + gap + arrow_space(right > 0)
            };
            let mut y = POPUP_BORDER;
            for j in start..i {
                rects[j] = Rect::new(x, y, x + width, y + sizes[j].2);
                tabs[j] = x + text_x() + left + TAB_SPACE;
                y += sizes[j].2;
            }
            bottom = bottom.max(y);
            x += width;
        }
        (rects, tabs, (x + POPUP_BORDER, bottom + POPUP_BORDER))
    });
    gdi32::dc::delete_dc(cpu, &[mem]);
    if let Some(m) = get_mut(user(cpu), h) {
        for ((it, r), tab) in m.items.iter_mut().zip(rects).zip(tabs) {
            it.rect = r;
            it.tab = tab;
        }
        m.width = size.0;
        m.height = size.1;
    }
    size
}

fn set_text_color(cpu: &mut Cpu, hdc: u32, color: u32) {
    let rgb = user(cpu).color(color);
    gdi32::dc::with(cpu, hdc, |d| d.attrs.text_color = rgb);
}

/// Draw `text` in `r` by DrawTextA's `flags`: in `color`, or embossed
/// when `gray`.
fn label(cpu: &mut Cpu, hdc: u32, text: &[u8], r: Rect, flags: u32, color: u32, gray: bool) {
    if gray {
        set_text_color(cpu, hdc, COLOR_BTNHIGHLIGHT);
        let mut shadow = r.offset(1, 1);
        text::draw_text_bytes(cpu, hdc, text, &mut shadow, flags);
    }
    set_text_color(cpu, hdc, color);
    let mut r = r;
    text::draw_text_bytes(cpu, hdc, text, &mut r, flags);
}

/// Draw an item where it was laid out: on a menu bar (`bar`) or in a
/// popup menu.
fn draw_item(cpu: &mut Cpu, hdc: u32, it: &Item, bar: bool) {
    let r = it.rect;
    if r.is_empty() {
        return;
    }
    if it.kind & MF_OWNERDRAW != 0 {
        // The owner draws it in WM_DRAWITEM (`next_owner_draw`, and
        // `bar_step` for a menu bar).
        return;
    }
    if it.kind & MF_SEPARATOR != 0 {
        if !bar {
            let y = r.top + r.height() / 2 - 1;
            let line = Rect::new(r.left + 1, y, r.right - 1, y + 1);
            paint::fill_color(cpu, hdc, line, COLOR_BTNSHADOW);
            paint::fill_color(cpu, hdc, line.offset(0, 1), COLOR_BTNHIGHLIGHT);
        }
        return;
    }
    let hilite = it.state & MF_HILITE != 0;
    let grayed = it.state & MF_GRAYED != 0;
    if bar {
        paint::fill_color(cpu, hdc, r, COLOR_MENU);
        if hilite {
            paint::edge(cpu, hdc, r, BDR_SUNKENOUTER, paint::BF_RECT);
        }
    } else {
        let back = if hilite { COLOR_HIGHLIGHT } else { COLOR_MENU };
        paint::fill_color(cpu, hdc, r, back);
    }
    let fore = if hilite && !bar {
        COLOR_HIGHLIGHTTEXT
    } else {
        COLOR_MENUTEXT
    };
    let color = if grayed { COLOR_GRAYTEXT } else { fore };
    if !bar {
        let check = metric(71);
        let cr = Rect::new(r.left + 2, r.top, r.left + 4 + check, r.bottom);
        let checked = it.state & MF_CHECKED != 0;
        let bitmap = if checked { it.checked } else { it.unchecked };
        if bitmap != 0 && !is_special_bitmap(bitmap) {
            let (bw, bh) = bitmap_size(cpu, bitmap);
            let at = (
                cr.left + (cr.width() - bw) / 2,
                r.top + (r.height() - bh) / 2,
            );
            text::draw_bitmap(cpu, hdc, bitmap, at, (0, 0));
        } else if checked && it.kind & MFT_RADIOCHECK != 0 {
            let center = (cr.left + cr.width() / 2, r.top + r.height() / 2);
            paint::disc(cpu, hdc, center, 3, color);
        } else if checked {
            paint::check_mark(cpu, hdc, cr, color);
        }
        if it.kind & MF_POPUP != 0 {
            if grayed && !hilite {
                submenu_arrow(cpu, hdc, r.offset(1, 1), COLOR_BTNHIGHLIGHT);
            }
            submenu_arrow(cpu, hdc, r, color);
        }
    }
    let flags = text::DT_SINGLELINE | text::DT_VCENTER;
    match &it.text {
        Some(text) if bar => {
            label(
                cpu,
                hdc,
                bar_text(text),
                r,
                flags | text::DT_CENTER,
                color,
                grayed && !hilite,
            );
        }
        Some(text) => {
            let (left, right) = split_tab(text);
            let gray = grayed && !hilite;
            let tr = Rect::new(r.left + text_x(), r.top, r.right, r.bottom);
            let (left, end) = split_right(left);
            label(cpu, hdc, left, tr, flags, color, gray);
            if let Some(part) = end {
                // Windows ends it 2 pixels after the column's widest text.
                let tr = Rect::new(tr.left, r.top, it.tab - TAB_SPACE + 2, r.bottom);
                label(cpu, hdc, part, tr, flags | text::DT_RIGHT, color, gray);
            }
            if let Some(right) = right {
                let tr = Rect::new(it.tab, r.top, r.right, r.bottom);
                label(cpu, hdc, right, tr, flags, color, gray);
            }
        }
        None if it.bitmap != 0 && !is_special_bitmap(it.bitmap) => {
            let (bw, bh) = bitmap_size(cpu, it.bitmap);
            let x = if bar {
                r.left + (r.width() - bw) / 2
            } else {
                r.left + text_x()
            };
            // On a bar it starts a pixel below the top of its row, whatever
            // its height (Windows 98 SE, fixtures/probe-menu-bar-rows). A
            // tall one is cut at the row's end here. That Windows draws at
            // least a line more, and makes the last row higher (#5497).
            let (y, bh) = if bar {
                (r.top + 1, bh.min(r.height() - 1))
            } else {
                (r.top + (r.height() - bh) / 2, bh)
            };
            if bh > 0 {
                text::draw_bitmap(cpu, hdc, it.bitmap, (x, y), (bw, bh));
            }
        }
        None => {}
    }
}

/// Draw the menu bar of `hwnd` in `rect` of `hdc`, a DC of the whole
/// window (window coordinates).
pub fn draw_bar(cpu: &mut Cpu, hwnd: u32, hdc: u32, rect: Rect) {
    let h = bar_menu(user(cpu), hwnd);
    with_font(cpu, hdc, |cpu| {
        paint::fill_color(cpu, hdc, rect, COLOR_MENU);
        if h == 0 {
            return;
        }
        layout_bar(cpu, h, hwnd, hdc, rect);
        let items = get(user(cpu), h)
            .map(|m| m.items.clone())
            .unwrap_or_default();
        for it in &items {
            let mut it = it.clone();
            it.rect = it.rect.intersect(&rect);
            draw_item(cpu, hdc, &it, true);
        }
    });
}

/// Draw the items `which` of `hwnd`'s menu bar `h` again, as their
/// selection changed: Windows draws only those, and has the owner draw
/// an owner-drawn one with ODA_SELECT, which tracking sends. Nothing when
/// the window has another bar by now.
fn redraw_bar_items(cpu: &mut Cpu, hwnd: u32, h: u32, which: &[u32]) {
    let state = user(cpu);
    let Some(rect) = bar_rect(state, hwnd).filter(|_| bar_menu(state, hwnd) == h) else {
        return;
    };
    let Some(items) = get(user(cpu), h).map(|m| m.items.clone()) else {
        return;
    };
    let hdc = paint::window_dc(cpu, hwnd, DCX_USESTYLE | DCX_WINDOW, None);
    if hdc == 0 {
        return;
    }
    let mut queue = Vec::new();
    with_font(cpu, hdc, |cpu| {
        for &i in which {
            let Some(it) = items.get(i as usize) else {
                continue;
            };
            if it.kind & MF_OWNERDRAW != 0 {
                queue.push((i, ODA_SELECT));
            } else {
                let mut it = it.clone();
                it.rect = it.rect.intersect(&rect);
                draw_item(cpu, hdc, &it, true);
            }
        }
    });
    paint::release_dc(cpu, &[hwnd, hdc]);
    if let Some(m) = get_mut(user(cpu), h) {
        for q in queue {
            if !m.od_queue.iter().any(|&(i, _)| i == q.0) {
                m.od_queue.push(q);
            }
        }
    }
}

/// Draw the popup menu `h` in its window `hwnd`.
fn draw_popup(cpu: &mut Cpu, h: u32, hwnd: u32) {
    let Some(r) = user(cpu)
        .window(hwnd)
        .map(|w| Rect::new(0, 0, w.rect.width(), w.rect.height()))
    else {
        return;
    };
    let hdc = paint::window_dc(cpu, hwnd, DCX_USESTYLE | DCX_WINDOW, None);
    if hdc == 0 {
        return;
    }
    let items = get(user(cpu), h)
        .map(|m| m.items.clone())
        .unwrap_or_default();
    with_font(cpu, hdc, |cpu| {
        paint::fill_color(cpu, hdc, r, COLOR_MENU);
        paint::edge(cpu, hdc, r, paint::EDGE_RAISED, paint::BF_RECT);
        for it in &items {
            draw_item(cpu, hdc, it, false);
        }
    });
    paint::release_dc(cpu, &[hwnd, hdc]);
    let queue = items
        .iter()
        .enumerate()
        .filter(|(_, it)| it.kind & MF_OWNERDRAW != 0 && !it.rect.is_empty())
        .map(|(i, _)| (i as u32, ODA_DRAWENTIRE))
        .collect();
    if let Some(m) = get_mut(user(cpu), h) {
        *m.od_queue = queue;
    }
}

/// Draw the items `which` of the popup menu `h` in `hwnd` again, as
/// their selection changed: Windows draws only those, and has the owner
/// draw an owner-drawn one with ODA_SELECT.
fn redraw_popup_items(cpu: &mut Cpu, h: u32, hwnd: u32, which: &[u32]) {
    let Some(items) = get(user(cpu), h).map(|m| m.items.clone()) else {
        return;
    };
    let hdc = paint::window_dc(cpu, hwnd, DCX_USESTYLE | DCX_WINDOW, None);
    if hdc == 0 {
        return;
    }
    let mut queue = Vec::new();
    with_font(cpu, hdc, |cpu| {
        for &i in which {
            let Some(it) = items.get(i as usize) else {
                continue;
            };
            if it.kind & MF_OWNERDRAW != 0 {
                queue.push((i, ODA_SELECT));
            } else {
                draw_item(cpu, hdc, it, false);
            }
        }
    });
    paint::release_dc(cpu, &[hwnd, hdc]);
    if let Some(m) = get_mut(user(cpu), h) {
        for q in queue {
            // A whole draw still waiting draws the item as it is now.
            if !m.od_queue.iter().any(|&(i, _)| i == q.0) {
                m.od_queue.push(q);
            }
        }
    }
}

/// The popup menu showing in the #32768 window `hwnd`.
fn popup_menu_of(state: &State, hwnd: u32) -> u32 {
    state
        .menus
        .iter()
        .position(|m| {
            m.as_ref()
                .is_some_and(|m| m.flags & MF_POPUP != 0 && m.hwnd == hwnd)
        })
        .map_or(0, |i| MENU_BASE + 4 * i as u32)
}

/// The window procedure of popup menus (class #32768).
pub fn popup_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (hwnd, msg) = (args[0], args[1]);
    match msg {
        WM_NCCREATE => Some(TRUE),
        WM_CREATE => Some(0),
        WM_MOUSEACTIVATE => Some(MA_NOACTIVATE),
        WM_ERASEBKGND => Some(1),
        // A popup menu has no frame: its edge is drawn with its items.
        WM_NCPAINT => Some(0),
        WM_PAINT => {
            let h = popup_menu_of(user(cpu), hwnd);
            if h != 0 {
                draw_popup(cpu, h, hwnd);
            }
            if let Some(w) = user(cpu).window_mut(hwnd) {
                w.update = Region::new();
                w.paint = 0;
            }
            Some(0)
        }
        _ => super::defwnd::def_window_proc(cpu, args),
    }
}

// Tracking.

/// The kinds of the menu tasks: SetMenu's and DrawMenuBar's
/// SetWindowPos, tracking, and painting a menu bar's owner-drawn items.
const K_SET_POS: u32 = 0;
const K_TRACK: u32 = 1;
/// DefWindowProcA's non-client painting of a window whose menu bar has
/// owner-drawn items (`paint_owner_drawn_bar`).
const K_BAR: u32 = 2;
/// Measuring the owner-drawn items of a menu bar for WM_NCCALCSIZE
/// (`measure_owner_drawn_bar`), and for GetMenuItemRect, whose arguments
/// follow at 5.
const K_MEASURE: u32 = 3;
const K_ITEM_RECT: u32 = 4;

/// The variables of K_BAR, K_MEASURE and K_ITEM_RECT for the item that is
/// being measured: its menu and its id.
const V_MENU: usize = 9;
const V_ITEM: usize = 10;

/// The calling thread's menu loop, from initialization until tracking ends.
pub(crate) fn tracking_on_current_thread(cpu: &Cpu) -> bool {
    task::any_running_on_current_thread(cpu, TASK_MENU, |vars| {
        vars.first() == Some(&K_TRACK)
            && vars
                .get(1 + Track::MODE_WORD)
                .is_some_and(|mode| mode & M_END == 0)
    })
}

/// The steps of tracking: going on with what is to do, and going on after
/// CreateWindowExA, showing a popup, GetMessageA and WM_MENUCHAR.
const S_RUN: u16 = 1;
const S_CREATED: u16 = 2;
const S_SHOWN: u16 = 3;
const S_GOT: u16 = 4;
const S_MENUCHAR: u16 = 5;
/// Going on after WM_MEASUREITEM and WM_DRAWITEM of an owner-drawn item.
const S_MEASURED: u16 = 6;
const S_DRAWN: u16 = 7;

/// What is tracked: a popup menu of TrackPopupMenu, the system menu
/// (else the menu bar); and the tracking's state: it ends, the top item
/// is clicked a second time to close it, WM_MENUCHAR answers the key
/// that started it.
const M_POPUP: u32 = 0x01;
const M_SYS: u32 = 0x02;
const M_END: u32 = 0x04;
const M_HIDE: u32 = 0x08;
const M_KEY_START: u32 = 0x10;
/// A menu bar's first item is still to be selected (`begin`): the one at
/// the point `x`, `y`, or with M_BY_KEY the one the character `x` names.
const M_START: u32 = 0x20;
const M_BY_KEY: u32 = 0x40;
/// The mouse selects, and WM_MENUSELECT says so (MF_MOUSESELECT).
const M_MOUSE: u32 = 0x80;

/// Where a menu that opens is: WM_INITMENUPOPUP is to be sent, its
/// window to be made, to be shown, or it shows.
const L_INIT: u32 = 0;
const L_WINDOW: u32 = 1;
const L_SHOW: u32 = 2;
const L_SHOWN: u32 = 3;
/// Between L_WINDOW and L_SHOW: its owner-drawn items are measured, from
/// the item at this state's place past L_MEASURE on.
const L_MEASURE: u32 = 0x100;

/// The scratch space of tracking: the MSG of its GetMessageA, then the
/// MEASUREITEMSTRUCT or DRAWITEMSTRUCT of an owner-drawn item.
const MSG_SCRATCH: u32 = 32;
const ITEM_SCRATCH: u32 = 48;
/// The sizes of MEASUREITEMSTRUCT and DRAWITEMSTRUCT.
const MEASURE_SIZE: u32 = 24;
const DRAW_SIZE: u32 = 48;

/// Where an owner-drawn item's structure of `size` bytes goes in
/// tracking's `room` bytes of scratch space at `scratch`: after the MSG.
/// Tracking that a state older than `OWNER_DRAWN` saved has the MSG's 32
/// bytes only, with the caller's return address and arguments right
/// above them. Its MEASUREITEMSTRUCT goes over the MSG, which tracking
/// has read by then and GetMessageA fills again, and its DRAWITEMSTRUCT
/// has no room: None.
fn item_struct_at(room: u32, scratch: u32, size: u32) -> Option<u32> {
    if room >= MSG_SCRATCH + size {
        Some(scratch + MSG_SCRATCH)
    } else if room >= size {
        Some(scratch)
    } else {
        None
    }
}

/// Owner-drawn items: ODT_MENU, and DRAWITEMSTRUCT's action and states.
const ODT_MENU: u32 = 1;
const ODA_DRAWENTIRE: u32 = 1;
const ODA_SELECT: u32 = 2;
const ODS_SELECTED: u32 = 0x0001;
const ODS_GRAYED: u32 = 0x0002;
const ODS_DISABLED: u32 = 0x0004;
const ODS_CHECKED: u32 = 0x0008;
const ODS_DEFAULT: u32 = 0x0020;

/// A menu open while tracking: the top one (the menu bar, the system
/// menu or TrackPopupMenu's) and the submenus open under it.
#[derive(Clone, Copy, Debug, Default)]
struct Level {
    menu: u32,
    /// Its #32768 window, or 0.
    hwnd: u32,
    state: u32,
    /// Whether its first item is selected when it shows.
    first: u32,
}

/// Tracking's state, kept in the task's variables.
#[derive(Clone, Debug, Default)]
struct Track {
    owner: u32,
    /// TPM_ flags.
    flags: u32,
    mode: u32,
    /// The command picked, or NONE.
    result: u32,
    /// Where TrackPopupMenu shows its menu; then the last message's
    /// point.
    x: i32,
    y: i32,
    /// A character WM_MENUCHAR is to be sent for.
    key: u32,
    levels: Vec<Level>,
    /// Windows to destroy, and messages to send to the owner.
    destroy: Vec<u32>,
    sends: Vec<[u32; 4]>,
    /// The owner-drawn item WM_DRAWITEM is drawing: its menu, its place,
    /// the DC lent for it and the menu font selected in that.
    drawing: [u32; 4],
    /// The bytes of scratch space the task has, from its start to the
    /// caller's return address: MSG_SCRATCH + ITEM_SCRATCH, or the MSG's
    /// only in tracking a state older than `OWNER_DRAWN` saved. Not
    /// saved: each step takes it from the task.
    room: u32,
}

impl Track {
    /// The flag of a WM_MENUSELECT that the mouse caused.
    fn by_mouse(&self) -> u32 {
        if self.mode & M_MOUSE != 0 {
            MF_MOUSESELECT << 16
        } else {
            0
        }
    }

    const MODE_WORD: usize = 2;

    fn encode(&self) -> Vec<u32> {
        let mut v = vec![
            self.owner,
            self.flags,
            self.mode,
            self.result,
            self.x as u32,
            self.y as u32,
            self.key,
            self.levels.len() as u32,
            self.destroy.len() as u32,
            self.sends.len() as u32,
        ];
        for l in &self.levels {
            v.extend([l.menu, l.hwnd, l.state, l.first]);
        }
        v.extend(&self.destroy);
        for s in &self.sends {
            v.extend(s);
        }
        v.extend(self.drawing);
        v
    }

    fn decode(v: &[u32]) -> Track {
        let at = |i: usize| v.get(i).copied().unwrap_or(0);
        let (nl, nd, ns) = (at(7) as usize, at(8) as usize, at(9) as usize);
        let mut p = 10;
        let levels = (0..nl)
            .map(|i| {
                let b = p + 4 * i;
                Level {
                    menu: at(b),
                    hwnd: at(b + 1),
                    state: at(b + 2),
                    first: at(b + 3),
                }
            })
            .collect();
        p += 4 * nl;
        let destroy = (0..nd).map(|i| at(p + i)).collect();
        p += nd;
        let sends = (0..ns)
            .map(|i| {
                let b = p + 4 * i;
                [at(b), at(b + 1), at(b + 2), at(b + 3)]
            })
            .collect();
        p += 4 * ns;
        let drawing = [at(p), at(p + 1), at(p + 2), at(p + 3)];
        Track {
            owner: at(0),
            flags: at(1),
            mode: at(Self::MODE_WORD),
            result: at(3),
            x: at(4) as i32,
            y: at(5) as i32,
            key: at(6),
            levels,
            destroy,
            sends,
            drawing,
            room: 0,
        }
    }

    /// The innermost menu open.
    fn current(&self) -> usize {
        self.levels.len().saturating_sub(1)
    }

    fn queue(&mut self, msg: u32, wp: u32, lp: u32) {
        self.sends.push([self.owner, msg, wp, lp]);
    }

    /// Tracking starts: WM_ENTERMENULOOP and WM_INITMENU.
    fn enter(&mut self, top: u32) {
        if self.flags & TPM_NONOTIFY == 0 {
            self.queue(WM_ENTERMENULOOP, (self.mode & M_POPUP != 0) as u32, 0);
            self.queue(WM_INITMENU, top, 0);
        }
    }
}

/// DefWindowProcA's WM_SYSCOMMAND with SC_MOUSEMENU or SC_KEYMENU: args
/// are the window, wParam and lParam. SC_MOUSEMENU's lParam is the point
/// on the screen, and its wParam has HTMENU or HTSYSMENU in the low bits;
/// SC_KEYMENU's lParam is the character pressed with Alt, 0 for Alt or
/// F10 alone.
pub fn track_bar(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (mut hwnd, wparam, lparam) = (args[0], args[1], args[2]);
    let mut tr = Track {
        result: NONE,
        ..Track::default()
    };
    if wparam & 0xFFF0 == SC_MOUSEMENU {
        let sys = wparam & 0xF == HTSYSMENU;
        let top = if sys {
            system_bar(cpu, hwnd)
        } else {
            bar_menu(user(cpu), hwnd)
        };
        if get(user(cpu), top).is_none() {
            return Some(0);
        }
        tr.owner = hwnd;
        tr.mode = M_START | M_MOUSE | if sys { M_SYS } else { 0 };
        (tr.x, tr.y) = point_of(lparam);
        tr.queue(WM_ENTERMENULOOP, 0, 0);
        return start(cpu, tr);
    }
    let ch = lparam & 0xFFFF;
    // The window whose menu it is: a child window has none.
    let state = user(cpu);
    while state
        .window(hwnd)
        .is_some_and(|w| w.style & (WS_CHILD | WS_POPUP) == WS_CHILD)
    {
        hwnd = state.parent(hwnd);
    }
    let Some(w) = state.window(hwnd).filter(|_| hwnd != DESKTOP) else {
        return Some(0);
    };
    let (style, menu) = (w.style, w.id);
    let mut top = menu;
    let mut sys = false;
    if menu == 0 || style & WS_MINIMIZE != 0 || ch == b' ' as u32 {
        if style & WS_SYSMENU == 0 {
            return Some(0);
        }
        top = system_bar(cpu, hwnd);
        sys = true;
    }
    if get(user(cpu), top).is_none() {
        return Some(0);
    }
    tr.owner = hwnd;
    tr.mode = M_START | M_BY_KEY | if sys { M_SYS } else { 0 };
    tr.x = ch as i32;
    tr.queue(WM_ENTERMENULOOP, 0, 0);
    start(cpu, tr)
}

/// The owner was told that tracking of its menu bar or system menu
/// starts. The menu that the window has now opens, and after WM_INITMENU
/// its first item is selected. So an owner may build its bar anew for
/// WM_ENTERMENULOOP, as Flight Simulator 2000 does. From then on this
/// menu is tracked for as long as it exists, even when the window gets
/// another one (fixtures/probe-menu-bar-rebuilt). M_START goes only once
/// an item is to be selected: `end` looks at it.
fn begin(cpu: &mut Cpu, tr: &mut Track) {
    let by_key = tr.mode & M_BY_KEY != 0;
    let Some(top) = tr.levels.first().map(|l| l.menu) else {
        let state = user(cpu);
        let mut top = bar_menu(state, tr.owner);
        let minimized = state
            .window(tr.owner)
            .is_some_and(|w| w.style & WS_MINIMIZE != 0);
        // A key goes to the bar that the window got, and F10 to the
        // system menu when the bar was taken away.
        if by_key && tr.x != b' ' as i32 && !minimized {
            if top != 0 {
                tr.mode &= !M_SYS;
            } else if tr.x == 0 {
                tr.mode |= M_SYS;
            }
        }
        if tr.mode & M_SYS != 0 {
            top = system_bar(cpu, tr.owner);
        }
        if get(user(cpu), top).is_some() {
            open_top(cpu, tr, top);
        } else if by_key && tr.x == 0 {
            // F10 with neither sends nothing more.
            tr.mode |= M_END;
            let state = user(cpu);
            if state.input.capture == tr.owner {
                state.input.capture = 0;
            }
        } else {
            end(cpu, tr);
        }
        return;
    };
    let sys = tr.mode & M_SYS != 0;
    tr.mode &= !M_START;
    if !sys && bar_menu(user(cpu), tr.owner) == top {
        layout_bar_now(cpu, tr.owner);
    }
    if !by_key {
        match hit(cpu, tr, (tr.x, tr.y)) {
            Some((0, Some(i))) => {
                select(cpu, tr, 0, i, true, false);
                show_sub_popup(cpu, tr, 0, false);
            }
            _ => end(cpu, tr),
        }
        return;
    }
    let ch = tr.x as u32;
    // The pointer may rest where the menu opens.
    (tr.x, tr.y) = user(cpu).input.cursor;
    if ch != 0 && ch != b' ' as u32 {
        let found = if sys {
            None
        } else {
            let page = crate::win32::nls::ansi(cpu);
            find_by_key(user(cpu), page, top, ch)
        };
        match found {
            Some(i) => {
                select(cpu, tr, 0, i, true, false);
                let r = exec_focused(cpu, tr, 0);
                if r != -2 {
                    finish(cpu, tr, r);
                }
            }
            None => {
                tr.key = ch;
                tr.mode |= M_KEY_START;
            }
        }
    } else if sys {
        select(cpu, tr, 0, 0, true, false);
        if ch == b' ' as u32 {
            show_sub_popup(cpu, tr, 0, true);
        }
    } else {
        move_selection(cpu, tr, 0, 1);
    }
}

/// The top menu of the menu bar or system menu is open: WM_INITMENU,
/// which names the window's bar for the system menu too
/// (fixtures/probe-menu-bar-rebuilt).
fn open_top(cpu: &mut Cpu, tr: &mut Track, top: u32) {
    if let Some(m) = get_mut(user(cpu), top) {
        clear_focus(m);
        m.hwnd = tr.owner;
    }
    tr.levels.push(Level {
        menu: top,
        state: L_SHOWN,
        ..Level::default()
    });
    let named = match bar_menu(user(cpu), tr.owner) {
        0 => top,
        bar => bar,
    };
    tr.queue(WM_INITMENU, named, 0);
}

/// TrackPopupMenu(hmenu, flags, x, y, reserved, hwnd, rect).
pub fn track_popup_menu(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    track_popup(
        cpu,
        args[0],
        args[1],
        (args[2] as i32, args[3] as i32),
        args[5],
    )
}

/// TrackPopupMenuEx(hmenu, flags, x, y, hwnd, params).
pub fn track_popup_menu_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    track_popup(
        cpu,
        args[0],
        args[1],
        (args[2] as i32, args[3] as i32),
        args[4],
    )
}

fn track_popup(cpu: &mut Cpu, h: u32, flags: u32, (x, y): (i32, i32), hwnd: u32) -> Option<u32> {
    let state = user(cpu);
    let Some(m) = get(state, h) else {
        set_error(cpu, ERROR_INVALID_MENU_HANDLE);
        return Some(FALSE);
    };
    if m.flags & MF_POPUP != 0 && m.hwnd != 0 && state.is_window(m.hwnd) {
        set_error(cpu, ERROR_POPUP_ALREADY_ACTIVE);
        return Some(FALSE);
    }
    if !state.is_window(hwnd) {
        set_error(cpu, ERROR_INVALID_WINDOW_HANDLE);
        return Some(FALSE);
    }
    let mut tr = Track {
        owner: hwnd,
        flags,
        mode: M_POPUP,
        result: NONE,
        x,
        y,
        ..Track::default()
    };
    tr.enter(h);
    if flags & TPM_NONOTIFY == 0 {
        tr.queue(WM_INITMENUPOPUP, h, 0);
    }
    tr.levels.push(Level {
        menu: h,
        state: L_WINDOW,
        ..Level::default()
    });
    start(cpu, tr)
}

/// Start tracking's task, with the mouse captured for it.
fn start(cpu: &mut Cpu, tr: Track) -> Option<u32> {
    if tr.mode & M_END == 0 {
        user(cpu).input.capture = tr.owner;
    }
    let mut vars = vec![K_TRACK];
    vars.extend(tr.encode());
    task::start(cpu, TASK_MENU, vars, MSG_SCRATCH + ITEM_SCRATCH)
}

/// Select the item `index` (or NONE) of the open menu `lv`, telling the
/// owner with WM_MENUSELECT when `send`. With nothing selected, `parent`
/// tells it of the item that opened the menu.
fn select(cpu: &mut Cpu, tr: &mut Track, lv: usize, index: u32, send: bool, parent: bool) {
    let h = tr.levels[lv].menu;
    let state = user(cpu);
    let Some(m) = get_mut(state, h) else {
        return;
    };
    if m.items.is_empty() || m.focus == index {
        return;
    }
    if index != NONE && index as usize >= m.items.len() {
        return;
    }
    let before = m.focus;
    clear_focus(m);
    m.focus = index;
    let sys = m.flags & MF_SYSMENU;
    let mut note = None;
    if let Some(it) = m.items.get_mut(index as usize) {
        if it.kind & MF_SEPARATOR == 0 {
            it.state |= MF_HILITE;
        }
        let low = if it.kind & MF_POPUP != 0 {
            index
        } else {
            it.id
        };
        note = Some((make_wp(low, it.kind | it.state | sys), h));
    } else if parent && lv > 0 {
        let p = tr.levels[lv - 1].menu;
        if let Some(pm) = get(state, p)
            && let Some(it) = pm.items.get(pm.focus as usize)
        {
            let hi = it.kind | it.state | (pm.flags & MF_SYSMENU);
            note = Some((make_wp(pm.focus, hi), p));
        }
    }
    let hwnd = tr.levels[lv].hwnd;
    let which: Vec<u32> = [before, index].into_iter().filter(|&i| i != NONE).collect();
    if hwnd != 0 {
        redraw_popup_items(cpu, h, hwnd, &which);
    } else if lv == 0 && tr.mode & (M_POPUP | M_SYS) == 0 {
        redraw_bar_items(cpu, tr.owner, h, &which);
    }
    if send && let Some((wp, lp)) = note {
        tr.queue(WM_MENUSELECT, wp | tr.by_mouse(), lp);
    }
}

/// Close the menus above `lv` for a key, or as the pointer goes to
/// another item of the bar: the owner of a menu bar or system menu gets
/// WM_MENUSELECT for the item that had opened them
/// (fixtures/probe-menu-bar-rebuilt).
fn close_noting(cpu: &mut Cpu, tr: &mut Track, lv: usize) {
    if tr.levels.len() <= lv + 1 {
        return;
    }
    close_above(cpu, tr, lv);
    let h = tr.levels[lv].menu;
    if tr.mode & M_POPUP == 0
        && let Some(m) = get(user(cpu), h)
        && let Some(it) = m.items.get(m.focus as usize)
    {
        let wp = make_wp(m.focus, it.kind | it.state | (m.flags & MF_SYSMENU));
        tr.queue(WM_MENUSELECT, wp | tr.by_mouse(), h);
    }
}

/// Left or Right on the menu bar: the item beside the selected one. Past
/// either end is the system menu, and from there the bar's first or last
/// item (fixtures/probe-menu-bar-rebuilt).
fn move_bar(cpu: &mut Cpu, tr: &mut Track, offset: i64) {
    let state = user(cpu);
    let sys = tr.mode & M_SYS != 0;
    let top = tr.levels[0].menu;
    let Some(m) = get(state, top) else {
        return;
    };
    let mut i = m.focus as i64 + offset;
    while (m.items.get(i as usize)).is_some_and(|it| it.kind & MF_SEPARATOR != 0) {
        i += offset;
    }
    let style = state.window(tr.owner).map_or(0, |w| w.style);
    let next = if m.focus == NONE || !sys && (0..m.items.len() as i64).contains(&i) {
        0
    } else if !sys {
        system_bar(cpu, tr.owner)
    } else if style & WS_MINIMIZE == 0 {
        bar_menu(state, tr.owner)
    } else {
        0
    };
    if get(user(cpu), next).is_none_or(|m| m.items.is_empty()) {
        move_selection(cpu, tr, 0, offset);
        return;
    }
    change_top(cpu, tr, next);
    move_selection(cpu, tr, 0, offset);
}

/// The tracking goes from the menu bar to the system menu `next`, or from
/// that to the bar `next`, with nothing selected there.
fn change_top(cpu: &mut Cpu, tr: &mut Track, next: u32) {
    let sys = tr.mode & M_SYS != 0;
    let top = tr.levels[0].menu;
    let mut before = NONE;
    if let Some(m) = get_mut(user(cpu), top) {
        before = m.focus;
        clear_focus(m);
    }
    if !sys && before != NONE {
        redraw_bar_items(cpu, tr.owner, top, &[before]);
    }
    if let Some(m) = get_mut(user(cpu), next) {
        clear_focus(m);
        m.hwnd = tr.owner;
    }
    tr.mode ^= M_SYS;
    tr.levels[0].menu = next;
}

/// Select the next item (`offset` 1) or the one before (-1) of the open
/// menu `lv` that isn't a separator, going round.
fn move_selection(cpu: &mut Cpu, tr: &mut Track, lv: usize, offset: i64) {
    let Some(m) = get(user(cpu), tr.levels[lv].menu) else {
        return;
    };
    let seps: Vec<bool> = m
        .items
        .iter()
        .map(|it| it.kind & MF_SEPARATOR != 0)
        .collect();
    let count = seps.len() as i64;
    let focus = m.focus;
    if count == 0 {
        return;
    }
    if focus != NONE {
        if count == 1 {
            return;
        }
        let mut i = focus as i64 + offset;
        while (0..count).contains(&i) {
            if !seps[i as usize] {
                select(cpu, tr, lv, i as u32, true, false);
                return;
            }
            i += offset;
        }
    }
    let mut i = if offset > 0 { 0 } else { count - 1 };
    while (0..count).contains(&i) {
        if !seps[i as usize] {
            select(cpu, tr, lv, i as u32, true, false);
            return;
        }
        i += offset;
    }
}

/// Close the menus open under the open menu `lv`.
fn close_above(cpu: &mut Cpu, tr: &mut Track, lv: usize) {
    while tr.levels.len() > lv + 1 {
        let l = tr.levels.pop().unwrap();
        if l.hwnd != 0 {
            tr.destroy.push(l.hwnd);
        }
        if let Some(m) = get_mut(user(cpu), l.menu) {
            if l.hwnd != 0 && m.hwnd == l.hwnd {
                m.hwnd = 0;
            }
            clear_focus(m);
        }
    }
}

/// Open the submenu of the selected item of the open menu `lv`, with its
/// first item selected when `first`: whether there is one to open.
fn show_sub_popup(cpu: &mut Cpu, tr: &mut Track, lv: usize, first: bool) -> bool {
    let state = user(cpu);
    let Some(m) = get(state, tr.levels[lv].menu) else {
        return false;
    };
    let Some(it) = m.items.get(m.focus as usize) else {
        return false;
    };
    if it.kind & MF_POPUP == 0
        || it.state & (MF_GRAYED | MF_DISABLED) != 0
        || get(state, it.submenu).is_none()
    {
        return false;
    }
    let sub = it.submenu;
    close_above(cpu, tr, lv);
    tr.levels.push(Level {
        menu: sub,
        hwnd: 0,
        state: L_INIT,
        first: first as u32,
    });
    true
}

/// Carry out the selected item of the open menu `lv`: its command id when
/// it is posted (or to be returned), -1 when there is none to carry out,
/// -2 when it opened a submenu.
fn exec_focused(cpu: &mut Cpu, tr: &mut Track, lv: usize) -> i64 {
    let state = user(cpu);
    let Some(m) = get(state, tr.levels[lv].menu) else {
        return -1;
    };
    let Some(it) = m.items.get(m.focus as usize) else {
        return -1;
    };
    if it.kind & MF_POPUP != 0 {
        show_sub_popup(cpu, tr, lv, true);
        return -2;
    }
    if it.state & (MF_GRAYED | MF_DISABLED) != 0 || it.kind & MF_SEPARATOR != 0 {
        return -1;
    }
    let (id, sys) = (it.id, m.flags & MF_SYSMENU != 0);
    if tr.flags & TPM_RETURNCMD == 0 {
        let (msg, lp) = if sys {
            (WM_SYSCOMMAND, make_long(tr.x, tr.y))
        } else {
            (WM_COMMAND, 0)
        };
        let tid = state.window(tr.owner).map_or(0, |w| w.tid);
        let (x, y) = state.input.cursor;
        let time = super::message::now_ms(cpu);
        let msg = Msg {
            hwnd: tr.owner,
            message: msg,
            wparam: id,
            lparam: lp,
            time,
            x,
            y,
            ..Msg::default()
        };
        super::message::post(cpu, tid, msg);
    }
    id as i64
}

/// Tracking ends with what `exec_focused` returned.
fn finish(cpu: &mut Cpu, tr: &mut Track, r: i64) {
    if r >= 0 {
        tr.result = r as u32;
    }
    end(cpu, tr);
}

/// Tracking ends: the popups go, the menu bar is unselected, and the
/// owner gets WM_MENUSELECT for no menu and WM_EXITMENULOOP. It gets
/// neither when a key started this and the owner destroyed its bar in
/// WM_INITMENU (fixtures/probe-menu-bar-rebuilt).
fn end(cpu: &mut Cpu, tr: &mut Track) {
    if tr.mode & M_END != 0 {
        return;
    }
    tr.mode |= M_END;
    tr.key = 0;
    let early = M_START | M_BY_KEY;
    let silent = tr.mode & (early | M_SYS) == early && !tr.levels.is_empty();
    if !tr.levels.is_empty() {
        close_above(cpu, tr, 0);
        let l = tr.levels.pop().unwrap();
        let mut before = NONE;
        if let Some(m) = get_mut(user(cpu), l.menu) {
            before = m.focus;
            clear_focus(m);
            if l.hwnd != 0 && m.hwnd == l.hwnd {
                m.hwnd = 0;
            }
        }
        if l.hwnd != 0 {
            tr.destroy.push(l.hwnd);
        } else if tr.mode & (M_POPUP | M_SYS) == 0 && before != NONE {
            redraw_bar_items(cpu, tr.owner, l.menu, &[before]);
        }
    }
    let state = user(cpu);
    if state.input.capture == tr.owner {
        state.input.capture = 0;
    }
    if state.is_window(tr.owner) && !silent {
        tr.queue(WM_MENUSELECT, make_wp(0, 0xFFFF), 0);
        tr.queue(WM_EXITMENULOOP, (tr.mode & M_POPUP != 0) as u32, 0);
    }
}

/// The open menu and item at the point (`x`, `y`) on the screen: the
/// innermost first, and on the menu bar or the system menu button for
/// the top one.
fn hit(cpu: &mut Cpu, tr: &Track, (x, y): (i32, i32)) -> Option<(usize, Option<u32>)> {
    let state = user(cpu);
    for (lv, l) in tr.levels.iter().enumerate().rev() {
        if l.hwnd != 0 {
            let r = state.screen_rect(l.hwnd);
            if r.contains(x, y) {
                return Some((lv, item_at(state, l.menu, x - r.left, y - r.top)));
            }
        } else if lv == 0 && tr.mode & M_SYS != 0 {
            if sys_button(state, tr.owner).is_some_and(|r| r.contains(x, y)) {
                return Some((0, Some(0)));
            }
        } else if lv == 0 && tr.mode & M_POPUP == 0 {
            let (wx, wy) = state.window_origin(tr.owner);
            let item = item_at(state, l.menu, x - wx, y - wy);
            // The window may have lost this bar since: its items count.
            let within = match bar_menu(state, tr.owner) == l.menu {
                true => bar_rect(state, tr.owner).is_some_and(|r| r.contains(x - wx, y - wy)),
                false => item.is_some(),
            };
            if within {
                return Some((0, item));
            }
        }
    }
    None
}

/// Select the item `i` of the open menu `lv`, closing what was open under
/// it.
fn switch_to(cpu: &mut Cpu, tr: &mut Track, lv: usize, i: u32) {
    if lv == 0 {
        close_noting(cpu, tr, lv);
    } else {
        close_above(cpu, tr, lv);
    }
    select(cpu, tr, lv, i, true, false);
}

/// A mouse message while tracking; `before` is where the pointer was at
/// the message before it. A menu window that goes sends WM_MOUSEMOVE to
/// a pointer that stands still. On a menu bar that selects nothing, so
/// Right and Left aren't taken back, and nor does a pointer that rests
/// where a menu opens (fixtures/probe-menu-bar-rebuilt).
fn mouse(cpu: &mut Cpu, tr: &mut Track, msg: &Msg, before: (i32, i32)) {
    if msg.message == WM_MOUSEMOVE && tr.mode & M_POPUP == 0 && before == (msg.x, msg.y) {
        return;
    }
    let mut found = hit(cpu, tr, (msg.x, msg.y));
    // With the system menu selected or open, the pointer selects no title.
    // On one it takes the selection from the open menu's item, and past
    // them it does nothing. A click on a title opens its menu
    // (fixtures/probe-menu-bar-rebuilt).
    if found.is_none()
        && tr.mode & M_SYS != 0
        && let Some(title) = title_at(user(cpu), tr.owner, (msg.x, msg.y))
    {
        if msg.message == WM_MOUSEMOVE && (title.is_none() || tr.levels.len() == 1) {
            return;
        }
        if title.is_some() && matches!(msg.message, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK) {
            tr.mode |= M_MOUSE;
            close_noting(cpu, tr, 0);
            let bar = bar_menu(user(cpu), tr.owner);
            change_top(cpu, tr, bar);
            found = Some((0, title));
        }
    }
    tr.mode |= M_MOUSE;
    let right = tr.flags & TPM_RIGHTBUTTON != 0;
    match msg.message {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => button_down(cpu, tr, found),
        WM_RBUTTONDOWN | WM_RBUTTONDBLCLK if right => button_down(cpu, tr, found),
        WM_LBUTTONUP => button_up(cpu, tr, found),
        WM_RBUTTONUP if right => button_up(cpu, tr, found),
        WM_MOUSEMOVE => match found {
            Some((lv, Some(i))) => {
                if focus(user(cpu), tr.levels[lv].menu) != i {
                    switch_to(cpu, tr, lv, i);
                    show_sub_popup(cpu, tr, lv, false);
                }
            }
            _ => {
                let cur = tr.current();
                select(cpu, tr, cur, NONE, true, true);
            }
        },
        _ => {}
    }
}

/// A button goes down: on an item it is selected and its submenu opens;
/// anywhere else tracking ends.
fn button_down(cpu: &mut Cpu, tr: &mut Track, found: Option<(usize, Option<u32>)>) {
    let Some((lv, Some(i))) = found else {
        end(cpu, tr);
        return;
    };
    if focus(user(cpu), tr.levels[lv].menu) != i {
        switch_to(cpu, tr, lv, i);
    }
    if tr.levels.len() == lv + 1 {
        // The release that follows belongs to the press that opens it.
        if show_sub_popup(cpu, tr, lv, false) && lv == 0 && tr.mode & M_POPUP == 0 {
            tr.mode &= !M_HIDE;
        }
    }
}

/// A button goes up: on the selected item its command is carried out;
/// on the top item a second time, its submenu closes and tracking ends.
fn button_up(cpu: &mut Cpu, tr: &mut Track, found: Option<(usize, Option<u32>)>) {
    let Some((lv, index)) = found else {
        if tr.mode & M_POPUP == 0 {
            end(cpu, tr);
        }
        return;
    };
    let h = tr.levels[lv].menu;
    if let Some(i) = index
        && focus(user(cpu), h) == i
    {
        let popup = item(user(cpu), (h, i as usize)).is_some_and(|it| it.kind & MF_POPUP != 0);
        if !popup {
            let r = exec_focused(cpu, tr, lv);
            if r >= 0 {
                finish(cpu, tr, r);
            }
            return;
        }
        if lv == 0 && tr.mode & M_HIDE != 0 {
            end(cpu, tr);
            return;
        }
    }
    if lv == 0 {
        tr.mode |= M_HIDE;
    }
}

/// A key goes down: what isn't for the menu is translated, for its
/// character.
fn key(cpu: &mut Cpu, tr: &mut Track, vk: u32, scratch: u32) -> Option<Next> {
    let cur = tr.current();
    let bar = tr.mode & M_POPUP == 0;
    tr.mode &= !M_MOUSE;
    match vk {
        VK_MENU | VK_F10 => end(cpu, tr),
        // They do nothing on the bar itself (fixtures/probe-menu-bar-rows).
        VK_HOME | VK_END if cur == 0 && bar => {}
        VK_HOME | VK_END => {
            select(cpu, tr, cur, NONE, false, false);
            move_selection(cpu, tr, cur, if vk == VK_HOME { 1 } else { -1 });
        }
        VK_UP | VK_DOWN => {
            if cur == 0 && bar {
                show_sub_popup(cpu, tr, 0, true);
            } else {
                move_selection(cpu, tr, cur, if vk == VK_UP { -1 } else { 1 });
            }
        }
        VK_LEFT => {
            let prev = cur.saturating_sub(1);
            close_noting(cpu, tr, prev);
            if prev == 0 && bar {
                move_bar(cpu, tr, -1);
                if cur > 0 {
                    show_sub_popup(cpu, tr, 0, true);
                }
            }
        }
        VK_RIGHT => {
            if (!bar || cur > 0) && show_sub_popup(cpu, tr, cur, true) {
                return None;
            }
            if bar {
                close_noting(cpu, tr, 0);
                move_bar(cpu, tr, 1);
                if cur > 0 {
                    show_sub_popup(cpu, tr, 0, true);
                }
            }
        }
        VK_ESCAPE => {
            if cur > 0 {
                close_noting(cpu, tr, cur - 1);
            } else {
                end(cpu, tr);
            }
        }
        _ => {
            return Some(Next::call(
                address_of(cpu, "TranslateMessage"),
                &[scratch],
                S_RUN,
            ));
        }
    }
    None
}

/// The item of `h` whose mnemonic matches `ch`, in either case.
fn find_by_key(state: &State, page: crate::win32::nls::CodePage, h: u32, ch: u32) -> Option<u32> {
    let m = get(state, h)?;
    m.items
        .iter()
        .position(|it| {
            it.text
                .as_deref()
                .is_some_and(|t| text::matches_mnemonic(page, t, ch))
        })
        .map(|i| i as u32)
}

/// A character: Enter and Space carry out the selected item, a mnemonic
/// its item; for another, the owner is asked with WM_MENUCHAR.
fn character(cpu: &mut Cpu, tr: &mut Track, ch: u32) {
    let cur = tr.current();
    if ch == b'\r' as u32 || ch == b' ' as u32 {
        let r = exec_focused(cpu, tr, cur);
        if r != -2 {
            finish(cpu, tr, r);
        }
        return;
    }
    if ch < 32 {
        return;
    }
    let page = crate::win32::nls::ansi(cpu);
    match find_by_key(user(cpu), page, tr.levels[cur].menu, ch) {
        Some(i) => {
            select(cpu, tr, cur, i, true, false);
            let r = exec_focused(cpu, tr, cur);
            if r != -2 {
                finish(cpu, tr, r);
            }
        }
        None => tr.key = ch,
    }
}

/// What WM_MENUCHAR returned: 2 in the high word picks the item in the
/// low word, 1 ends tracking.
fn menu_char(cpu: &mut Cpu, tr: &mut Track, value: u32) {
    let started = tr.mode & M_KEY_START != 0;
    tr.mode &= !M_KEY_START;
    tr.key = 0;
    if tr.mode & M_END != 0 {
        return;
    }
    let cur = tr.current();
    match value >> 16 {
        2 => {
            select(cpu, tr, cur, value & 0xFFFF, true, false);
            let r = exec_focused(cpu, tr, cur);
            if r != -2 {
                finish(cpu, tr, r);
            }
        }
        1 => end(cpu, tr),
        _ if started => end(cpu, tr),
        _ => {}
    }
}

/// A message GetMessageA took while tracking.
fn got(cpu: &mut Cpu, tr: &mut Track, value: u32, scratch: u32) -> Next {
    let msg = Msg::read(cpu, scratch);
    let before = (tr.x, tr.y);
    // The pointer's place in another message doesn't count as its move.
    if (WM_MOUSEMOVE..=WM_MBUTTONDBLCLK).contains(&msg.message) {
        tr.x = msg.x;
        tr.y = msg.y;
    }
    if value == 0 || value == NONE {
        // WM_QUIT ends tracking and stays for the program's loop.
        if msg.message == WM_QUIT {
            super::message::post_quit_message(cpu, &[msg.wparam]);
        }
        end(cpu, tr);
        return reconcile(cpu, tr, scratch);
    }
    match msg.message {
        WM_CANCELMODE => end(cpu, tr),
        WM_MOUSEMOVE..=WM_MBUTTONDBLCLK => mouse(cpu, tr, &msg, before),
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if let Some(next) = key(cpu, tr, msg.wparam, scratch) {
                return next;
            }
        }
        WM_CHAR | WM_SYSCHAR => character(cpu, tr, msg.wparam),
        WM_KEYDOWN..=WM_SYSDEADCHAR => {}
        _ => return Next::call(address_of(cpu, "DispatchMessageA"), &[scratch], S_RUN),
    }
    reconcile(cpu, tr, scratch)
}

/// Where the open menu `lv`, `w` by `h`, goes on the screen: under its
/// menu bar item or the system menu button, or beside its item in the
/// menu it opens from; on the other side when there is no room.
fn popup_pos(cpu: &mut Cpu, tr: &Track, lv: usize, (w, h): (i32, i32)) -> (i32, i32) {
    let (sw, sh) = sysparams::screen_size(cpu);
    let state = user(cpu);
    let (mut x, mut y);
    let mut other_x = None;
    let mut other_y = None;
    if lv == 0 {
        (x, y) = (tr.x, tr.y);
        if tr.flags & TPM_RIGHTALIGN != 0 {
            x -= w;
        } else if tr.flags & TPM_CENTERALIGN != 0 {
            x -= w / 2;
        }
        if tr.flags & TPM_BOTTOMALIGN != 0 {
            y -= h;
        } else if tr.flags & TPM_VCENTERALIGN != 0 {
            y -= h / 2;
        }
    } else {
        let parent = tr.levels[lv - 1];
        let r = get(state, parent.menu)
            .and_then(|m| m.items.get(m.focus as usize))
            .map_or(Rect::default(), |it| it.rect);
        if parent.hwnd != 0 {
            let pr = state.screen_rect(parent.hwnd);
            x = pr.left + r.right;
            y = pr.top + r.top - POPUP_BORDER;
            other_x = Some(pr.left + r.left - w);
        } else if tr.mode & M_SYS != 0 {
            let b = sys_button(state, tr.owner).unwrap_or_default();
            (x, y) = (b.left, b.bottom);
            other_y = Some(b.top - h);
        } else {
            let (wx, wy) = state.window_origin(tr.owner);
            x = wx + r.left;
            y = wy + r.bottom;
            other_y = Some(wy + r.top - h);
        }
    }
    if x + w > sw {
        x = other_x.filter(|&o| o >= 0).unwrap_or(sw - w);
    }
    if y + h > sh {
        y = other_y.filter(|&o| o >= 0).unwrap_or(sh - h);
    }
    (x.max(0), y.max(0))
}

/// Do the next thing tracking has to do: destroy the windows of menus
/// that closed, send the owner what it is to be told, open the menus to
/// open; then end, or take the next message.
fn reconcile(cpu: &mut Cpu, tr: &mut Track, scratch: u32) -> Next {
    loop {
        if tr.mode & M_END == 0 {
            let state = user(cpu);
            let gone = tr.levels.iter().any(|l| get(state, l.menu).is_none());
            if gone || !state.is_window(tr.owner) {
                end(cpu, tr);
            }
        }
        if !tr.destroy.is_empty() {
            let hwnd = tr.destroy.remove(0);
            if user(cpu).is_window(hwnd) {
                return Next::call(address_of(cpu, "DestroyWindow"), &[hwnd], S_RUN);
            }
            continue;
        }
        if !tr.sends.is_empty() {
            let [hwnd, msg, wp, lp] = tr.sends.remove(0);
            return super::window::send(cpu, hwnd, msg, wp, lp, S_RUN);
        }
        if tr.mode & (M_START | M_END) == M_START {
            begin(cpu, tr);
            continue;
        }
        if tr.key != 0 && tr.mode & M_END == 0 {
            let h = tr.levels[tr.current()].menu;
            let flags = get(user(cpu), h).map_or(0, |m| m.flags);
            let wp = make_wp(tr.key, flags);
            return super::window::send(cpu, tr.owner, WM_MENUCHAR, wp, h, S_MENUCHAR);
        }
        if let Some(lv) = tr.levels.iter().position(|l| l.state != L_SHOWN) {
            let l = tr.levels[lv];
            match l.state {
                L_INIT => {
                    tr.levels[lv].state = L_WINDOW;
                    if tr.flags & TPM_NONOTIFY == 0 && lv > 0 {
                        let parent = tr.levels[lv - 1].menu;
                        let (pos, sys) = get(user(cpu), parent)
                            .map_or((0, 0), |m| (m.focus, (m.flags & MF_SYSMENU != 0) as u32));
                        let lp = make_wp(pos, sys);
                        return super::window::send(
                            cpu,
                            tr.owner,
                            WM_INITMENUPOPUP,
                            l.menu,
                            lp,
                            S_RUN,
                        );
                    }
                }
                L_WINDOW => {
                    tr.levels[lv].state = L_MEASURE;
                }
                s if s >= L_MEASURE && s - L_MEASURE < MAX_ITEMS => {
                    if let Some(next) = measure_next(cpu, tr, lv, scratch) {
                        return next;
                    }
                    if lv > 0 && tr.mode & M_SYS != 0 && lv == 1 {
                        init_sys_popup(cpu, l.menu, tr.owner);
                    }
                    if let Some(m) = get_mut(user(cpu), l.menu) {
                        clear_focus(m);
                    }
                    let size = layout_popup(cpu, l.menu);
                    let (x, y) = popup_pos(cpu, tr, lv, size);
                    tr.levels[lv].state = L_SHOW;
                    let instance = user(cpu).window(tr.owner).map_or(0, |w| w.instance);
                    let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
                    let args = [
                        ex,
                        POPUP_ATOM,
                        0,
                        WS_POPUP,
                        x as u32,
                        y as u32,
                        size.0 as u32,
                        size.1 as u32,
                        tr.owner,
                        0,
                        instance,
                        l.menu,
                    ];
                    return Next::call(address_of(cpu, "CreateWindowExA"), &args, S_CREATED);
                }
                _ => {
                    tr.levels[lv].state = L_SHOWN;
                    let flags = SWP_SHOWWINDOW | SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE;
                    let args = [l.hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags];
                    return Next::call(address_of(cpu, "SetWindowPos"), &args, S_SHOWN);
                }
            }
            continue;
        }
        // The menu bar's item still waits to be drawn unselected when
        // tracking ends.
        if let Some(next) = next_owner_draw(cpu, tr, scratch) {
            return next;
        }
        if tr.mode & M_END != 0 {
            let result = if tr.mode & M_POPUP == 0 {
                0
            } else if tr.flags & TPM_RETURNCMD == 0 {
                TRUE
            } else if tr.result == NONE {
                0
            } else {
                tr.result
            };
            return Next::Done(result);
        }
        return Next::call(address_of(cpu, "GetMessageA"), &[scratch, 0, 0, 0], S_GOT);
    }
}

/// The most items a menu's owner-drawn items are looked through for.
const MAX_ITEMS: u32 = 0x10000;

/// The place of the first owner-drawn item of the menu `h` from `from`
/// on.
fn owner_drawn_from(state: &State, h: u32, from: u32) -> Option<u32> {
    let m = get(state, h)?;
    let at = m
        .items
        .iter()
        .skip(from as usize)
        .position(|it| it.kind & MF_OWNERDRAW != 0)?;
    Some(from + at as u32)
}

/// Ask the owner for the size of the next owner-drawn item of the open
/// menu `lv`, which is being measured (L_MEASURE): WM_MEASUREITEM with
/// a MEASUREITEMSTRUCT in the scratch space. None when all are measured.
fn measure_next(cpu: &mut Cpu, tr: &mut Track, lv: usize, scratch: u32) -> Option<Next> {
    let at = item_struct_at(tr.room, scratch, MEASURE_SIZE)?;
    let l = tr.levels[lv];
    let i = owner_drawn_from(user(cpu), l.menu, l.state - L_MEASURE)?;
    let (id, data) = item(user(cpu), (l.menu, i as usize)).map(|it| (it.id, it.data))?;
    // Windows 98 starts the height as the menu font's (13 for 8-point
    // MS Sans Serif), where NT starts it as the dialog base unit's.
    let height = menu_font_height(cpu) as u32;
    for (k, v) in [ODT_MENU, 0, id, 0, height, data].into_iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * k as u32, v);
    }
    tr.levels[lv].state = L_MEASURE + i + 1;
    Some(super::window::send(
        cpu,
        tr.owner,
        WM_MEASUREITEM,
        0,
        at,
        S_MEASURED,
    ))
}

/// The height of the menu font, tmHeight.
fn menu_font_height(cpu: &mut Cpu) -> i32 {
    let Some(mem) = gdi32::dc::create_compatible_dc(cpu, &[0]).filter(|&d| d != 0) else {
        return 0;
    };
    let height = with_font(cpu, mem, |cpu| font::metrics(cpu, mem).unwrap_or_default().height);
    gdi32::dc::delete_dc(cpu, &[mem]);
    height
}

/// The owner answered WM_MEASUREITEM: the item keeps the size.
fn measured(cpu: &mut Cpu, tr: &Track, scratch: u32) {
    let Some(l) = tr.levels.iter().find(|l| l.state > L_MEASURE) else {
        return;
    };
    let Some(at) = item_struct_at(tr.room, scratch, MEASURE_SIZE) else {
        return;
    };
    let width = cpu.bus.guest_read_32(at + 12) as i32;
    let height = cpu.bus.guest_read_32(at + 16) as i32;
    let pos = (l.menu, (l.state - L_MEASURE - 1) as usize);
    if let Some(it) = item_mut(user(cpu), pos) {
        *it.measured = (width.max(0), height.max(0));
    }
}

/// Have the owner draw the next owner-drawn item waiting in an open
/// popup, or in the menu bar that is tracked (`Menu::od_queue`):
/// WM_DRAWITEM with a DRAWITEMSTRUCT in the scratch space. None when no
/// item waits.
fn next_owner_draw(cpu: &mut Cpu, tr: &mut Track, scratch: u32) -> Option<Next> {
    // Each menu, its window, and the menu bar's rectangle for the bar,
    // whose items are clipped to it as `bar_step` clips them. Whether a
    // menu is a popup goes by where it shows, not by MF_POPUP, which a
    // menu from CreateMenu that TrackPopupMenuA shows lacks.
    let mut menus: Vec<(u32, u32, Option<Rect>)> = tr
        .levels
        .iter()
        .filter(|l| l.hwnd != 0 && l.state == L_SHOWN)
        .map(|l| (l.menu, l.hwnd, None))
        .collect();
    if tr.mode & M_POPUP == 0 {
        let h = bar_menu(user(cpu), tr.owner);
        if h != 0 {
            let bar = bar_rect(user(cpu), tr.owner).unwrap_or_default();
            menus.push((h, tr.owner, Some(bar)));
        }
    }
    let Some(at) = item_struct_at(tr.room, scratch, DRAW_SIZE) else {
        // No room to draw them in: the items waiting are dropped, so
        // that none is drawn late when the menu shows next.
        for (h, _, _) in menus {
            if let Some(m) = get_mut(user(cpu), h) {
                m.od_queue.clear();
            }
        }
        return None;
    };
    for (h, hwnd, bar) in menus {
        let Some((i, action)) = get_mut(user(cpu), h)
            .and_then(|m| (!m.od_queue.is_empty()).then(|| m.od_queue.remove(0)))
        else {
            continue;
        };
        let Some(mut it) = item(user(cpu), (h, i as usize)).cloned() else {
            continue;
        };
        if it.kind & MF_OWNERDRAW == 0 {
            continue;
        }
        if let Some(bar) = bar {
            it.rect = it.rect.intersect(&bar);
            if it.rect.is_empty() {
                continue;
            }
        }
        let border = if bar.is_none() { POPUP_BORDER } else { 0 };
        let Some((hdc, font)) = item_dc(cpu, hwnd, border) else {
            continue;
        };
        write_draw_item(cpu, at, &it, action, h, hdc, border);
        tr.drawing = [h, i, hdc, font];
        return Some(super::window::send(
            cpu,
            tr.owner,
            WM_DRAWITEM,
            0,
            at,
            S_DRAWN,
        ));
    }
    None
}

/// A DC of the whole window `hwnd` for the owner to draw a menu item in,
/// and the font selected in it. As on Windows 98, it has the menu font,
/// the menu's text and background colours, and its origin `border`
/// pixels in from the window's corner: a popup's client area, inside its
/// 3-pixel edge, or the window's corner for a menu bar.
fn item_dc(cpu: &mut Cpu, hwnd: u32, border: i32) -> Option<(u32, u32)> {
    let hdc = paint::window_dc(cpu, hwnd, DCX_USESTYLE | DCX_WINDOW, None);
    if hdc == 0 {
        return None;
    }
    let log = super::sysparams::sans_serif(cpu, false);
    let font = gdi32::add(
        cpu,
        gdi32::Kind::Font {
            font: gdi32::Font { log },
        },
    );
    let (fore, back) = (user(cpu).color(COLOR_MENUTEXT), user(cpu).color(COLOR_MENU));
    gdi32::dc::with(cpu, hdc, |d| {
        d.attrs.font = font;
        d.attrs.text_color = fore;
        d.attrs.bk_color = back;
        d.attrs.window_org = (-border, -border);
    });
    Some((hdc, font))
}

/// Write the DRAWITEMSTRUCT of the item `it` of the menu `h` at `at`:
/// its `action`, its states, the DC and its place in that DC, whose
/// origin is `border` pixels in.
fn write_draw_item(cpu: &mut Cpu, at: u32, it: &Item, action: u32, h: u32, hdc: u32, border: i32) {
    let mut state = 0;
    if it.state & MF_CHECKED != 0 {
        state |= ODS_CHECKED;
    }
    if it.state & MF_GRAYED != 0 {
        state |= ODS_GRAYED | ODS_DISABLED;
    }
    if it.state & MF_DISABLED != 0 {
        state |= ODS_DISABLED;
    }
    if it.state & MF_HILITE != 0 {
        state |= ODS_SELECTED;
    }
    if it.state & MFS_DEFAULT != 0 {
        state |= ODS_DEFAULT;
    }
    let r = it.rect.offset(-border, -border);
    let words = [
        ODT_MENU,
        0,
        it.id,
        action,
        state,
        h,
        hdc,
        r.left as u32,
        r.top as u32,
        r.right as u32,
        r.bottom as u32,
        it.data,
    ];
    for (k, v) in words.into_iter().enumerate() {
        cpu.bus.guest_write_32(at + 4 * k as u32, v);
    }
}

/// The owner drew the item in WM_DRAWITEM: Windows draws a submenu's
/// arrow over it, and the DC goes back.
fn drawn(cpu: &mut Cpu, tr: &mut Track) {
    let [h, i, hdc, font] = std::mem::take(&mut tr.drawing);
    // The DC is of the popup's window that `next_owner_draw` drew in,
    // or of the owner's for its menu bar.
    let popup = tr
        .levels
        .iter()
        .find(|l| l.menu == h && l.hwnd != 0)
        .map(|l| l.hwnd);
    let hwnd = popup.unwrap_or(tr.owner);
    item_drawn(cpu, hwnd, popup.is_some(), h, i, hdc, font);
}

/// The owner drew the item `i` of the menu `h` on `hdc` of `hwnd`, with
/// `font` selected: an item of a popup menu (`popup`) that opens a
/// submenu gets its arrow, and the DC and the font go.
fn item_drawn(cpu: &mut Cpu, hwnd: u32, popup: bool, h: u32, i: u32, hdc: u32, font: u32) {
    if hdc == 0 {
        return;
    }
    // The arrow goes where the item is in the window, whatever origin
    // the owner left the DC with.
    gdi32::dc::with(cpu, hdc, |d| {
        d.attrs.window_org = (0, 0);
        d.attrs.viewport_org = (0, 0);
    });
    if let Some(it) = item(user(cpu), (h, i as usize)).cloned()
        && popup
        && it.kind & MF_POPUP != 0
    {
        // It isn't greyed with its item.
        let color = if it.state & MF_HILITE != 0 {
            COLOR_HIGHLIGHTTEXT
        } else {
            COLOR_MENUTEXT
        };
        submenu_arrow(cpu, hdc, it.rect, color);
    }
    paint::release_dc(cpu, &[hwnd, hdc]);
    gdi32::delete_object(cpu, &[font]);
}

// The owner-drawn items of a menu bar.

/// The K_BAR task's variables are the window, the region to paint, what
/// DefWindowProcA returns, the place of the item to look at next, and
/// the DC and the font lent for the item being drawn. The place has
/// this bit once the items are measured and drawing them has started.
const BAR_DRAWING: u32 = 0x8000_0000;

/// Whether `hwnd` shows a menu bar whose owner draws one of its items.
/// A hidden or minimized window shows no bar, so its owner isn't asked
/// to draw one.
pub fn has_owner_drawn_bar(state: &State, hwnd: u32) -> bool {
    let h = bar_menu(state, hwnd);
    h != 0
        && state.is_visible(hwnd)
        && bar_rect(state, hwnd).is_some()
        && owner_drawn_from(state, h, 0).is_some()
}

/// Paint the non-client area of `hwnd`, whose menu bar has owner-drawn
/// items, where the region `rgn` is, for DefWindowProcA, which returns
/// `result`. As Windows 98 does, the window is asked the size of each
/// item that wasn't measured yet (WM_MEASUREITEM), the frame and the bar
/// are drawn, and the window draws each item in WM_DRAWITEM with
/// ODA_DRAWENTIRE.
pub fn paint_owner_drawn_bar(cpu: &mut Cpu, hwnd: u32, rgn: u32, result: u32) -> Option<u32> {
    let vars = vec![K_BAR, hwnd, rgn, result, 0, 0, 0];
    task::start(cpu, TASK_MENU, vars, DRAW_SIZE)
}

/// Whether an owner-drawn item of the menu bar of `hwnd` wasn't measured
/// yet. The bar may have no room yet: the first WM_NCCALCSIZE gives it.
fn unmeasured_bar(state: &State, hwnd: u32) -> bool {
    get(state, bar_menu(state, hwnd)).is_some_and(|m| m.items.iter().any(unmeasured))
}

/// Whether `it` is an owner-drawn item that wasn't measured yet.
fn unmeasured(it: &Item) -> bool {
    it.kind & MF_OWNERDRAW != 0 && *it.measured == (0, 0)
}

/// DefWindowProcA's WM_NCCALCSIZE, which returns 0: the client area for
/// the window rectangle at `at`, after the window `hwnd` was asked the size
/// of each owner-drawn item of its menu bar that wasn't measured yet.
/// Windows 98 SE asks here, also for a hidden window, and once for each item
/// (fixtures/probe-owner-drawn-bar). Chessmaster 4000 Turbo paints its
/// frame itself, so asking only for WM_NCPAINT left its titles without a
/// width, and a click on one opened another's menu.
pub fn calc_size(cpu: &mut Cpu, hwnd: u32, at: u32) -> Option<u32> {
    if !unmeasured_bar(user(cpu), hwnd) {
        write_client(cpu, hwnd, at);
        return Some(0);
    }
    let vars = vec![K_MEASURE, hwnd, 0, 0, 0, at, 0];
    task::start(cpu, TASK_MENU, vars, DRAW_SIZE)
}

/// Put the client area in place of the rectangle of `hwnd` at `at`.
fn write_client(cpu: &mut Cpu, hwnd: u32, at: u32) {
    if at != 0 {
        let r = Rect::read(cpu, at);
        super::window::client_for(cpu, hwnd, r).write(cpu, at);
    }
}

/// Ask the window for the size of the next item of its menu bar `h` that
/// wasn't measured, from the one after the task's variable 4 on. None when
/// all are.
fn measure_bar_next(cpu: &mut Cpu, t: &mut Task, h: u32) -> Option<Next> {
    let from = t.var(4) as usize;
    let m = get(user(cpu), h)?;
    let i = from + m.items.iter().skip(from).position(unmeasured)?;
    let (id, data) = (m.items[i].id, m.items[i].data);
    let height = menu_font_height(cpu) as u32;
    for (k, v) in [ODT_MENU, 0, id, 0, height, data].into_iter().enumerate() {
        cpu.bus.guest_write_32(t.scratch + 4 * k as u32, v);
    }
    t.vars[4] = i as u32 + 1;
    t.set(V_MENU, h);
    t.set(V_ITEM, id);
    // A window that resizes itself as it is asked isn't asked for the same
    // item again meanwhile, which would never end.
    if let Some(it) = item_mut(user(cpu), (h, i)) {
        *it.measured = (0, 1);
    }
    Some(super::window::send(cpu, t.var(1), WM_MEASUREITEM, 0, t.scratch, S_MEASURED))
}

/// The steps of the K_MEASURE and K_ITEM_RECT tasks.
fn measure_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let hwnd = t.var(1);
    let h = bar_menu(user(cpu), hwnd);
    if t.step == S_MEASURED {
        bar_item_measured(cpu, t, h);
    }
    if let Some(next) = measure_bar_next(cpu, t, h) {
        return next;
    }
    if t.var(0) == K_MEASURE {
        write_client(cpu, hwnd, t.var(5));
        return Next::Done(t.var(3));
    }
    let found = find(user(cpu), t.var(6), t.var(7), true);
    Next::Done(found.map_or(FALSE, |found| item_rect(cpu, t.var(5), found, t.var(8))))
}

/// The window answered WM_MEASUREITEM for the item of its menu bar `h`
/// before the task's variable 4: the item keeps the size. Another item can
/// be there by now, if the window changed its menu as it was asked: that
/// one keeps its own.
fn bar_item_measured(cpu: &mut Cpu, t: &Task, h: u32) {
    let width = cpu.bus.guest_read_32(t.scratch + 12) as i32;
    let height = cpu.bus.guest_read_32(t.scratch + 16) as i32;
    if h == t.var(V_MENU)
        && let Some(it) = item_mut(user(cpu), (h, (t.var(4) - 1) as usize))
        && it.id == t.var(V_ITEM)
    {
        // The height is kept as a popup's is, though the bar's item is as
        // high as the bar (`measure`). An owner that leaves the structure
        // as it came still answers with the font's height. One that answers
        // 0 by 0 isn't asked again either (fixtures/probe-owner-drawn-bar),
        // so that its item isn't taken for one that was never measured.
        *it.measured = (width.max(0), height.max(1));
    }
}

/// The steps of the K_BAR task.
fn bar_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let (hwnd, at) = (t.var(1), t.scratch);
    let h = bar_menu(user(cpu), hwnd);
    match t.step {
        S_MEASURED => bar_item_measured(cpu, t, h),
        S_DRAWN => {
            let i = (t.var(4) & !BAR_DRAWING) - 1;
            item_drawn(cpu, hwnd, false, h, i, t.var(5), t.var(6));
            t.vars[5] = 0;
            t.vars[6] = 0;
        }
        _ => {}
    }
    if t.var(4) & BAR_DRAWING == 0 {
        if let Some(next) = measure_bar_next(cpu, t, h) {
            return next;
        }
        super::defwnd::nc_paint(cpu, hwnd, t.var(2));
        t.vars[4] = BAR_DRAWING;
    }
    let bar = bar_rect(user(cpu), hwnd).unwrap_or_default();
    let mut from = t.var(4) & !BAR_DRAWING;
    while let Some(i) = owner_drawn_from(user(cpu), h, from) {
        from = i + 1;
        let Some(mut it) = item(user(cpu), (h, i as usize)).cloned() else {
            break;
        };
        it.rect = it.rect.intersect(&bar);
        if it.rect.is_empty() {
            continue;
        }
        let Some((hdc, font)) = item_dc(cpu, hwnd, 0) else {
            break;
        };
        write_draw_item(cpu, at, &it, ODA_DRAWENTIRE, h, hdc, 0);
        t.vars[4] = BAR_DRAWING | from;
        t.vars[5] = hdc;
        t.vars[6] = font;
        return super::window::send(cpu, hwnd, WM_DRAWITEM, 0, at, S_DRAWN);
    }
    Next::Done(t.var(3))
}

/// The steps of the menu tasks.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.var(0) == K_SET_POS {
        return match t.step {
            0 => {
                let flags =
                    SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED;
                Next::call(
                    address_of(cpu, "SetWindowPos"),
                    &[t.var(1), 0, 0, 0, 0, 0, flags],
                    1,
                )
            }
            _ => Next::Done(TRUE),
        };
    }
    if t.var(0) == K_BAR {
        return bar_step(cpu, t);
    }
    if matches!(t.var(0), K_MEASURE | K_ITEM_RECT) {
        return measure_step(cpu, t);
    }
    let mut tr = Track::decode(t.vars.get(1..).unwrap_or(&[]));
    if t.scratch != 0 {
        tr.room = t.resume.1.wrapping_sub(t.scratch);
    }
    let next = match t.step {
        S_CREATED => {
            if let Some(lv) = tr.levels.iter().position(|l| l.state == L_SHOW) {
                if value == 0 {
                    tr.levels.truncate(lv);
                    end(cpu, &mut tr);
                } else {
                    tr.levels[lv].hwnd = value;
                    if let Some(m) = get_mut(user(cpu), tr.levels[lv].menu) {
                        m.hwnd = value;
                    }
                }
            }
            reconcile(cpu, &mut tr, t.scratch)
        }
        S_SHOWN => {
            if let Some(lv) = tr.levels.iter().rposition(|l| l.hwnd != 0) {
                let l = tr.levels[lv];
                draw_popup(cpu, l.menu, l.hwnd);
                if l.first != 0 {
                    tr.levels[lv].first = 0;
                    move_selection(cpu, &mut tr, lv, 1);
                }
            }
            reconcile(cpu, &mut tr, t.scratch)
        }
        S_GOT => got(cpu, &mut tr, value, t.scratch),
        S_MENUCHAR => {
            menu_char(cpu, &mut tr, value);
            reconcile(cpu, &mut tr, t.scratch)
        }
        S_MEASURED => {
            measured(cpu, &tr, t.scratch);
            reconcile(cpu, &mut tr, t.scratch)
        }
        S_DRAWN => {
            drawn(cpu, &mut tr);
            reconcile(cpu, &mut tr, t.scratch)
        }
        _ => reconcile(cpu, &mut tr, t.scratch),
    };
    t.vars.truncate(1);
    t.vars.extend(tr.encode());
    next
}

crate::state_fields!(Item {
    kind,
    state,
    id,
    submenu,
    checked,
    unchecked,
    data,
    text,
    bitmap,
    rect,
    tab,
    measured
});

crate::state_fields!(Menu {
    pid,
    flags,
    items,
    width,
    height,
    hwnd,
    focus,
    help_id,
    od_queue
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win32::user32::window::WS_CAPTION;

    /// Windows 98 SE's menu bar on a WS_OVERLAPPEDWINDOW at (20, 20),
    /// with "File", "Special", "Window" and "Help" in 8-point MS Sans
    /// Serif: GetMenuItemRect gives (24, 43)-(52, 61) for "File" and
    /// (150, 43)-(184, 61) for "Help", items 18 high on a bar 19 high.
    #[test]
    fn bar_items_are_laid_out_as_windows_98_does() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let h = new_menu(user(&mut cpu), 0, 0);
        for (i, text) in ["&File", "&Special", "&Window", "&Help"].iter().enumerate() {
            let info = info_of(0, i as u32 + 1, 0, Some(text.as_bytes().to_vec()));
            insert_item(&mut cpu, h, NONE, MF_BYPOSITION, &info);
        }
        let w = Window {
            style: WS_CAPTION | WS_SYSMENU | WS_THICKFRAME,
            rect: Rect::new(20, 20, 440, 220),
            id: h,
            ..Window::default()
        };
        let hwnd = user(&mut cpu).new_window(w).expect("a window");
        // A menu that came with the window doesn't know it before
        // WM_NCCALCSIZE lays out the bar.
        assert_eq!(bar_window(user(&mut cpu), h, 0), 0);
        assert_eq!(bar_window(user(&mut cpu), h, hwnd), hwnd);
        let r = Rect::new(20, 20, 440, 220);
        let client = super::super::window::client_for(&mut cpu, hwnd, r);
        user(&mut cpu).window_mut(hwnd).unwrap().client = client;
        assert_eq!(bar_window(user(&mut cpu), h, 0), hwnd);
        let state = user(&mut cpu);
        let (x, y) = state.window_origin(hwnd);
        let rect = |pos| item(state, (h, pos)).unwrap().rect.offset(x, y);
        assert_eq!(rect(0), Rect::new(24, 43, 52, 61), "File");
        assert_eq!(rect(3), Rect::new(150, 43, 184, 61), "Help");
    }

    /// A window of `width` by 200 whose menu bar has the items `texts`,
    /// each with its type, and the rows it is laid out in: the client
    /// area's top, and each item's place in the window.
    fn bar_rows(width: i32, texts: &[(&str, u32)]) -> (i32, Vec<(i32, i32)>) {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let h = new_menu(user(&mut cpu), 0, 0);
        for (i, &(text, kind)) in texts.iter().enumerate() {
            let info = info_of(kind, i as u32 + 1, 0, Some(text.as_bytes().to_vec()));
            insert_item(&mut cpu, h, NONE, MF_BYPOSITION, &info);
        }
        let r = Rect::new(0, 0, width, 200);
        let w = Window {
            style: WS_CAPTION | WS_SYSMENU | WS_THICKFRAME,
            rect: r,
            id: h,
            ..Window::default()
        };
        let hwnd = user(&mut cpu).new_window(w).expect("a window");
        let client = super::super::window::client_for(&mut cpu, hwnd, r);
        user(&mut cpu).window_mut(hwnd).unwrap().client = client;
        let state = user(&mut cpu);
        // The whole of the bar is HTMENU.
        let bar = bar_rect(state, hwnd).expect("a bar");
        assert_eq!(bar.bottom, client.top);
        let hit = |y| super::super::input::hit_test(state, hwnd, 30, y);
        assert_eq!(hit(client.top - 1), super::super::input::HTMENU);
        assert_ne!(hit(client.top), super::super::input::HTMENU);
        let items = &get(state, h).unwrap().items;
        (client.top, items.iter().map(|it| (it.rect.left, it.rect.top)).collect())
    }

    /// A bar is as high as the room WM_NCCALCSIZE made for it: another
    /// window with the same menu, or a menu that changes without
    /// DrawMenuBar, doesn't change where a window's client area starts.
    /// The hit test and the frame went by the last layout, and left a gap
    /// in the frame or covered the client area.
    #[test]
    fn a_menu_bar_keeps_the_room_its_window_has() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let h = new_menu(user(&mut cpu), 0, 0);
        for i in 0..6 {
            let info = info_of(0, i + 1, 0, Some(b"Longer title".to_vec()));
            insert_item(&mut cpu, h, NONE, MF_BYPOSITION, &info);
        }
        let [narrow, wide] = [180, 600].map(|width| {
            let r = Rect::new(0, 0, width, 200);
            let w = Window {
                style: WS_CAPTION | WS_SYSMENU | WS_THICKFRAME,
                rect: r,
                id: h,
                ..Window::default()
            };
            let hwnd = user(&mut cpu).new_window(w).expect("a window");
            let client = super::super::window::client_for(&mut cpu, hwnd, r);
            user(&mut cpu).window_mut(hwnd).unwrap().client = client;
            (hwnd, client.top)
        });
        // Three rows of two titles, and one row.
        assert_eq!((narrow.1, wide.1), (78, 42));
        let check = |cpu: &mut Cpu, what| {
            for (hwnd, top) in [narrow, wide] {
                layout_bar_now(cpu, hwnd);
                let state = user(cpu);
                assert_eq!(bar_rect(state, hwnd).unwrap().bottom, top, "{what}");
                let hit = super::super::input::hit_test(state, hwnd, 30, top - 1);
                assert_eq!(hit, super::super::input::HTMENU, "{what}");
            }
        };
        check(&mut cpu, "a shared menu");
        get_mut(user(&mut cpu), h).unwrap().items.truncate(1);
        check(&mut cpu, "a menu with one item left");
    }

    /// The titles that don't fit go to more rows, and the client area
    /// starts below them. The numbers are Windows 98 SE's
    /// (fixtures/probe-menu-bar-rows). The smallest layout of Chessmaster
    /// 4000 Turbo has its bar in four rows, and with one here the menus of
    /// the lower three didn't open.
    #[test]
    fn a_menu_bar_takes_the_rows_its_titles_need() {
        let names = ["File", "Edit", "Search", "Window", "Longer title", "Help", "&Options", "x"];
        let all = names.map(|n| (n, 0));
        let one_row = [4, 32, 62, 108, 159, 223, 257, 305].map(|x| (x, 23));
        assert_eq!(bar_rows(400, &all), (42, one_row.to_vec()));
        // The last ends 4 pixels before the end.
        let (top, at) = bar_rows(330, &all);
        assert_eq!((top, at[6], at[7]), (60, (257, 23), (4, 41)));
        let (top, at) = bar_rows(180, &all);
        assert_eq!(top, 78);
        let rows = [(4, 23), (32, 23), (62, 23), (108, 23), (4, 41), (68, 41), (102, 41), (4, 59)];
        assert_eq!(at, rows);

        let breaks = [
            ("File", 0),
            ("Edit", 0),
            ("Break", MF_MENUBREAK),
            ("Four", 0),
            ("Bar break", MF_MENUBARBREAK),
            ("Six", 0),
        ];
        let rows = [(4, 23), (32, 23), (4, 41), (44, 41), (4, 59), (62, 59)];
        assert_eq!(bar_rows(400, &breaks), (78, rows.to_vec()));

        let right = [("File", 0), ("Right", MF_RIGHTJUSTIFY), ("After it", 0), ("Last of all", 0)];
        let at = |width| bar_rows(width, &right).1;
        assert_eq!(at(400), [(4, 23), (260, 23), (297, 23), (339, 23)]);
        assert_eq!(at(180), [(4, 23), (40, 23), (77, 23), (119, 41)]);
        assert_eq!(at(150), [(4, 23), (32, 23), (69, 23), (89, 41)]);
        assert_eq!(at(112), [(4, 23), (32, 23), (9, 41), (51, 59)]);
    }

    /// An owner-drawn item of a menu bar that ModifyMenuA changes keeps
    /// its size, as on Windows 98 SE (fixtures/probe-owner-drawn-bar). One
    /// that AppendMenuA adds in WM_INITMENU, which isn't measured yet,
    /// leaves the others where they are, so a click opens the menu under it.
    #[test]
    fn a_changed_owner_drawn_bar_item_keeps_its_place() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let h = new_menu(user(&mut cpu), 0, 0);
        for id in [1, 2] {
            let info = info_of(MF_OWNERDRAW, id, 0, None);
            insert_item(&mut cpu, h, NONE, MF_BYPOSITION, &info);
        }
        for it in &mut get_mut(user(&mut cpu), h).unwrap().items {
            *it.measured = (40, 13);
        }
        let r = Rect::new(20, 20, 440, 220);
        let w = Window {
            style: WS_CAPTION | WS_SYSMENU | WS_THICKFRAME,
            rect: r,
            id: h,
            ..Window::default()
        };
        let hwnd = user(&mut cpu).new_window(w).expect("a window");
        let client = super::super::window::client_for(&mut cpu, hwnd, r);
        user(&mut cpu).window_mut(hwnd).unwrap().client = client;
        layout_bar_now(&mut cpu, hwnd);
        let rects = |cpu: &mut Cpu| [0, 1].map(|pos| item(user(cpu), (h, pos)).unwrap().rect);
        let before = rects(&mut cpu);
        assert!(before[0].width() > 40, "laid out as the owner measured it");
        let info = info_of(MF_OWNERDRAW | MF_GRAYED, 1, 0, None);
        set_info(user(&mut cpu), (h, 0), &info).unwrap();
        assert!(!unmeasured_bar(user(&mut cpu), hwnd), "measured again");
        layout_bar_now(&mut cpu, hwnd);
        assert_eq!(rects(&mut cpu), before);
        let info = info_of(MF_OWNERDRAW, 3, 0, None);
        insert_item(&mut cpu, h, NONE, MF_BYPOSITION, &info);
        assert!(unmeasured_bar(user(&mut cpu), hwnd), "a new item has no size");
        layout_bar_now(&mut cpu, hwnd);
        assert_eq!(rects(&mut cpu), before);
    }

    /// An 08h at the start of a bar item's text stays in the text, isn't
    /// measured and leaves the item where it is; only MF_HELP moves one to
    /// the right end. In a popup item it counts for the width (Windows 98
    /// SE, fixtures/probe-menu-right-text).
    #[test]
    fn a_backspace_in_an_items_text_moves_no_bar_item() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let hdc = gdi32::dc::create_compatible_dc(&mut cpu, &[0]).unwrap();
        let mut bar = |flags: u32, last: &[u8]| {
            let h = new_menu(user(&mut cpu), 0, 0);
            for (flags, text) in [(0, &b"File"[..]), (flags, last)] {
                let info = info_of(flags, 1, 0, Some(text.to_vec()));
                insert_item(&mut cpu, h, NONE, MF_BYPOSITION, &info);
            }
            layout_bar(&mut cpu, h, 0, hdc, Rect::new(0, 0, 400, 18));
            let it = item(user(&mut cpu), (h, 1)).unwrap();
            (it.rect, it.kind & MF_HELP, it.text.clone().unwrap())
        };
        let plain = bar(0, b"Help");
        let marked = bar(0, b"\x08Help");
        assert_eq!(marked, (plain.0, 0, b"\x08Help".to_vec()));
        assert_eq!(bar(MF_HELP, b"Help").0.right, 400);
        let width = |cpu: &mut Cpu, text: &[u8]| {
            let it = Item { text: Some(text.to_vec()), ..Item::default() };
            measure(cpu, hdc, &it, false).0
        };
        assert!(width(&mut cpu, b"Pause\x08F3") > width(&mut cpu, b"PauseF3"));
        assert_eq!(split_right(b"\x08F3"), (&b""[..], None));
    }

    /// An owner-drawn separator of a popup has the size its owner gave: it
    /// is measured and drawn by the owner on Windows 98 SE
    /// (fixtures/probe-menu-template-data).
    #[test]
    fn an_owner_drawn_separator_has_its_owners_size() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let h = new_menu(user(&mut cpu), MF_POPUP, 0);
        for flags in [MF_OWNERDRAW | MF_SEPARATOR, MF_SEPARATOR] {
            let info = info_of(flags, 1, 0, None);
            insert_item(&mut cpu, h, NONE, MF_BYPOSITION, &info);
        }
        *item_mut(user(&mut cpu), (h, 0)).unwrap().measured = (50, 20);
        layout_popup(&mut cpu, h);
        let height = |cpu: &mut Cpu, i| item(user(cpu), (h, i)).unwrap().rect.height();
        assert_eq!(height(&mut cpu, 0), 20);
        assert_eq!(height(&mut cpu, 1), metric(55) / 2);
    }

    /// The widths of popups with an owner-drawn item among others, as on
    /// Windows 98 SE (fixtures/probe-menu-arrow): they were 19 pixels too
    /// narrow, and the item's owner drew over the room for an arrow.
    #[test]
    fn an_owner_drawn_item_among_others_widens_the_popup() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        /// The other items' texts, None for a separator.
        type Others = &'static [Option<&'static [u8]>];
        const SEPARATOR: Option<&[u8]> = None;
        let cases: [(Others, i32, i32); 8] = [
            (&[], 60, 78),
            (&[SEPARATOR], 10, 47),
            (&[SEPARATOR], 60, 97),
            (&[Some(b"Plain")], 30, 71),
            (&[Some(b"Plain")], 45, 82),
            (&[Some(b"Plain"), SEPARATOR], 60, 97),
            (&[Some(b"Plain\tF1")], 60, 115),
            (&[Some(b"Plain\tF1"), Some(b"A longer text")], 60, 125),
        ];
        for (others, asked, width) in cases {
            let h = new_menu(user(&mut cpu), MF_POPUP, 0);
            for text in others {
                let flags = if text.is_none() { MF_SEPARATOR } else { 0 };
                let info = info_of(flags, 1, 0, text.map(<[u8]>::to_vec));
                insert_item(&mut cpu, h, NONE, MF_BYPOSITION, &info);
            }
            let info = info_of(MF_OWNERDRAW, 2, 0, None);
            insert_item(&mut cpu, h, NONE, MF_BYPOSITION, &info);
            let at = (h, others.len());
            *item_mut(user(&mut cpu), at).unwrap().measured = (asked, 20);
            let (w, _) = layout_popup(&mut cpu, h);
            assert_eq!(w, width, "{others:?} and {asked}");
        }
    }

    /// The arrow of an item that opens a submenu is 10 pixels from the
    /// item's right end and 4 by 7 whatever the item's height, and a low
    /// item cuts it off. A popup is 2 pixels wider without text after a
    /// tab. Both as on Windows 98 SE (fixtures/probe-menu-arrow).
    #[test]
    fn a_submenus_arrow_is_where_windows_98_draws_it() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let hdc = gdi32::dc::create_compatible_dc(&mut cpu, &[0]).unwrap();
        let bmp = gdi32::bitmap::create_compatible_bitmap(&mut cpu, &[hdc, 30, 40]).unwrap();
        gdi32::dc::select_object(&mut cpu, &[hdc, bmp]);
        for (height, rows) in [(8, 3..8), (13, 3..10), (17, 4..11), (18, 4..11), (30, 10..17)] {
            let all = Rect::new(0, 0, 30, 40);
            paint::fill_color(&mut cpu, hdc, all, COLOR_HIGHLIGHTTEXT);
            submenu_arrow(&mut cpu, hdc, Rect::new(0, 0, 30, height), COLOR_MENUTEXT);
            let black = |cpu: &mut Cpu, x: i32, y: i32| {
                gdi32::draw::get_pixel(cpu, &[hdc, x as u32, y as u32]) == Some(0)
            };
            let drawn: Vec<i32> = (0..40).filter(|&y| black(&mut cpu, 20, y)).collect();
            assert_eq!(drawn, rows.collect::<Vec<_>>(), "{height} high");
            assert!(!(0..40).any(|y| black(&mut cpu, 19, y) || black(&mut cpu, 24, y)));
        }
        let mut width = |texts: [&[u8]; 2]| {
            let h = new_menu(user(&mut cpu), MF_POPUP, 0);
            for text in texts {
                let info = info_of(0, 1, 0, Some(text.to_vec()));
                insert_item(&mut cpu, h, NONE, MF_BYPOSITION, &info);
            }
            layout_popup(&mut cpu, h).0
        };
        assert_eq!(width([b"Plain", b"Longer text"]), 101);
        assert_eq!(width([b"Plain\tF1", b"Longer text"]), 119);
        assert_eq!(width([b"Plain", b"Longer text\tCtrl+S"]), 135);
    }

    /// The text after an 08h ends where the column's widest text would, and
    /// a gap is between it and the item's own: columns 25 to 53 and 83 to
    /// 93 of the window on Windows 98 SE, its border 3 of them
    /// (fixtures/probe-menu-right-text).
    #[test]
    fn text_after_a_backspace_is_drawn_at_its_columns_right_end() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let h = new_menu(user(&mut cpu), MF_POPUP, 0);
        for text in [&b"Pause\x08F3"[..], b"New Game\x08F2", b"Exit\x08Alt+X"] {
            let info = info_of(0, 1, 0, Some(text.to_vec()));
            insert_item(&mut cpu, h, NONE, MF_BYPOSITION, &info);
        }
        let (w, height) = layout_popup(&mut cpu, h);
        let hdc = gdi32::dc::create_compatible_dc(&mut cpu, &[0]).unwrap();
        let size = [hdc, w as u32, height as u32];
        let bitmap = gdi32::bitmap::create_compatible_bitmap(&mut cpu, &size).unwrap();
        gdi32::dc::select_object(&mut cpu, &[hdc, bitmap]);
        let all = [hdc, 0, 0, w as u32, height as u32, 0x00FF_0062];
        gdi32::draw::pat_blt(&mut cpu, &all);
        gdi32::dc::with(&mut cpu, hdc, |d| d.attrs.bk_mode = TRANSPARENT);
        let it = item(user(&mut cpu), (h, 0)).unwrap().clone();
        with_font(&mut cpu, hdc, |cpu| draw_item(cpu, hdc, &it, false));
        let mut dark = |x: i32| {
            (it.rect.top..it.rect.bottom).any(|y| {
                gdi32::draw::get_pixel(&mut cpu, &[hdc, x as u32, y as u32]) == Some(0)
            })
        };
        let columns: Vec<i32> = (0..w).filter(|&x| dark(x)).collect();
        let gap = columns.windows(2).find(|c| c[1] - c[0] >= 6).unwrap();
        let (first, last) = (columns[0], columns[columns.len() - 1]);
        assert_eq!((first, gap[0], gap[1], last), (25, 53, 83, 93));
    }

    /// Windows 98 SE's File popup from the same window: at (24, 61), 131
    /// by 66, items 17 high and a separator 9 high, item text 22 pixels
    /// in and "Ctrl+S" at x = 106 on the screen.
    #[test]
    fn popup_items_are_laid_out_as_windows_98_does() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let h = new_menu(user(&mut cpu), MF_POPUP, 0);
        let items: [(u32, Option<&str>); 4] = [
            (0, Some("&Open...")),
            (0, Some("Save &As...\tCtrl+S")),
            (MF_SEPARATOR, None),
            (0, Some("E&xit")),
        ];
        for (i, (flags, text)) in items.iter().enumerate() {
            let text = text.map(|t| t.as_bytes().to_vec());
            let info = info_of(*flags, i as u32 + 1, 0, text);
            insert_item(&mut cpu, h, NONE, MF_BYPOSITION, &info);
        }
        assert_eq!(layout_popup(&mut cpu, h), (131, 66));
        let state = user(&mut cpu);
        let rect = |pos| item(state, (h, pos)).unwrap().rect;
        assert_eq!(rect(0), Rect::new(3, 3, 128, 20), "Open");
        assert_eq!(rect(1), Rect::new(3, 20, 128, 37), "Save As");
        assert_eq!(rect(2), Rect::new(3, 37, 128, 46), "the separator");
        assert_eq!(rect(3), Rect::new(3, 46, 128, 63), "Exit");
        assert_eq!(item(state, (h, 1)).unwrap().tab + 24, 106, "Ctrl+S");
        assert_eq!(text_x(), 22);
    }

    /// A program that puts back the standard system menu in WM_INITMENU
    /// (GetSystemMenu with TRUE) still gets it opened by a click on the
    /// system menu button, unless it had asked for the menu before.
    #[test]
    fn a_system_menu_put_back_in_wm_initmenu_opens_by_a_click() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let w = Window {
            style: WS_CAPTION | WS_SYSMENU | WS_THICKFRAME,
            rect: Rect::new(20, 20, 440, 220),
            ..Window::default()
        };
        let hwnd = user(&mut cpu).new_window(w).expect("a window");
        let button = sys_button(user(&mut cpu), hwnd).expect("a button");
        let mut tr = Track {
            owner: hwnd,
            mode: M_START | M_MOUSE | M_SYS,
            result: NONE,
            x: button.left + 1,
            y: button.top + 1,
            ..Track::default()
        };
        begin(&mut cpu, &mut tr);
        let bar = tr.levels[0].menu;
        assert_eq!(tr.sends, [[hwnd, WM_INITMENU, bar, 0]]);
        get_system_menu(&mut cpu, &[hwnd, TRUE]);
        assert_eq!(system_bar(&mut cpu, hwnd), bar, "the same handle");
        begin(&mut cpu, &mut tr);
        assert_eq!(tr.mode & (M_START | M_END), 0, "tracking goes on");
        assert_eq!(tr.levels.len(), 2, "its popup is to open");

        // The program got the menu, so it is another one that goes back.
        get_system_menu(&mut cpu, &[hwnd, 0]);
        get_system_menu(&mut cpu, &[hwnd, TRUE]);
        assert!(get(user(&mut cpu), bar).is_none(), "tracking ends");
        assert_ne!(system_bar(&mut cpu, hwnd), bar);
    }

    /// Without the way through the system menu, Right on the last title
    /// goes to the first, and Left on the first to the last.
    #[test]
    fn right_and_left_past_the_bars_ends_go_to_the_system_menu() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let state = user(&mut cpu);
        let bar = new_menu(state, 0, 0);
        get_mut(state, bar).unwrap().items = vec![Item::default(); 2];
        let w = Window {
            id: bar,
            style: WS_CAPTION | WS_SYSMENU,
            rect: Rect::new(20, 20, 440, 220),
            client: Rect::new(24, 70, 436, 216),
            ..Window::default()
        };
        let hwnd = state.new_window(w).expect("a window");
        let sys = system_bar(&mut cpu, hwnd);
        let mut tr = Track {
            owner: hwnd,
            result: NONE,
            levels: vec![Level {
                menu: bar,
                state: L_SHOWN,
                ..Level::default()
            }],
            ..Track::default()
        };
        let mut at = Vec::new();
        for offset in [1, 1, 1, 1, -1, -1] {
            move_bar(&mut cpu, &mut tr, offset);
            let menu = tr.levels[0].menu;
            at.push((menu, focus(user(&mut cpu), menu)));
        }
        let want = [(bar, 0), (bar, 1), (sys, 0), (bar, 0), (sys, 0), (bar, 1)];
        assert_eq!(at, want);
        // The pointer stands on the second title, then moves on it.
        let place = Rect::new(40, 0, 80, 20);
        let items = &mut get_mut(user(&mut cpu), bar).unwrap().items;
        items[0].rect = Rect::new(0, 0, 40, 20);
        items[1].rect = place;
        select(&mut cpu, &mut tr, 0, 0, false, false);
        let (wx, wy) = user(&mut cpu).window_origin(hwnd);
        let shown = bar_rect(user(&mut cpu), hwnd).expect("the bar shows");
        for it in &mut get_mut(user(&mut cpu), bar).unwrap().items {
            it.rect.top = shown.top;
            it.rect.bottom = shown.bottom;
        }
        let msg = Msg {
            message: WM_MOUSEMOVE,
            x: wx + place.left + 5,
            y: wy + shown.top + 2,
            ..Msg::default()
        };
        mouse(&mut cpu, &mut tr, &msg, (msg.x, msg.y));
        assert_eq!(focus(user(&mut cpu), bar), 0, "it stands still");
        mouse(&mut cpu, &mut tr, &msg, (msg.x + 1, msg.y));
        assert_eq!(focus(user(&mut cpu), bar), 1);
        // With the system menu selected, the pointer does nothing on the
        // bar. A click on a title goes to it, and its menu stays open at
        // the release, whatever an earlier release left. One past the
        // titles ends the tracking.
        let popup = new_menu(user(&mut cpu), 0, 0);
        let title = &mut get_mut(user(&mut cpu), bar).unwrap().items[1];
        (title.kind, title.submenu) = (MF_POPUP, popup);
        tr.mode |= M_HIDE;
        for (x, down) in [(msg.x, Some(1)), (msg.x + 100, None)] {
            move_bar(&mut cpu, &mut tr, 1);
            let msg = Msg { x, ..msg };
            mouse(&mut cpu, &mut tr, &msg, (x + 1, msg.y));
            assert_eq!((tr.levels[0].menu, tr.mode & M_END), (sys, 0));
            assert_eq!(focus(user(&mut cpu), sys), 0);
            let click = Msg {
                message: WM_LBUTTONDOWN,
                ..msg
            };
            mouse(&mut cpu, &mut tr, &click, (x, msg.y));
            assert_eq!(tr.mode & M_END != 0, down.is_none());
            if let Some(title) = down {
                assert_eq!(tr.levels[0].menu, bar);
                assert_eq!(focus(user(&mut cpu), bar), title);
                let release = Msg {
                    message: WM_LBUTTONUP,
                    ..msg
                };
                mouse(&mut cpu, &mut tr, &release, (x, msg.y));
                assert_eq!((tr.mode & M_END, tr.levels.len()), (0, 2));
                close_above(&mut cpu, &mut tr, 0);
            }
        }
        // A grayed title opens no menu, and its second click ends the
        // tracking.
        get_mut(user(&mut cpu), bar).unwrap().items[1].state |= MF_GRAYED;
        tr.mode &= !(M_END | M_HIDE);
        tr.levels = vec![Level {
            menu: bar,
            state: L_SHOWN,
            ..Level::default()
        }];
        let found = Some((0, Some(1)));
        for ends in [false, true] {
            button_down(&mut cpu, &mut tr, found);
            button_up(&mut cpu, &mut tr, found);
            assert_eq!(tr.mode & M_END != 0, ends);
        }
    }

    /// Tracking from a state older than `OWNER_DRAWN` has scratch space
    /// for the MSG only: it measures an owner-drawn item over the MSG,
    /// and draws none, as a DRAWITEMSTRUCT would overwrite the caller's
    /// return address above the MSG (#1630). Tracking started since
    /// keeps both after the MSG.
    #[test]
    fn owner_drawn_structures_fit_the_scratch_space() {
        let new = MSG_SCRATCH + ITEM_SCRATCH;
        let at = |room, size| item_struct_at(room, 0x1000, size);
        assert_eq!(at(new, MEASURE_SIZE), Some(0x1000 + MSG_SCRATCH));
        assert_eq!(at(new, DRAW_SIZE), Some(0x1000 + MSG_SCRATCH));
        assert_eq!(at(MSG_SCRATCH, MEASURE_SIZE), Some(0x1000));
        assert_eq!(at(MSG_SCRATCH, DRAW_SIZE), None);
    }

    /// Tracking with no room for a DRAWITEMSTRUCT drops the items waiting
    /// to be drawn and sends no WM_DRAWITEM (#1630).
    #[test]
    fn tracking_without_item_room_sends_no_owner_draw_messages() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        super::super::init(&mut cpu);
        let h = new_menu(user(&mut cpu), MF_POPUP, 0);
        let info = info_of(MF_OWNERDRAW, 1, 0, None);
        insert_item(&mut cpu, h, NONE, MF_BYPOSITION, &info);
        if let Some(m) = get_mut(user(&mut cpu), h) {
            *m.od_queue = vec![(0, ODA_SELECT)];
        }
        let mut tr = Track {
            owner: 1,
            mode: M_POPUP,
            levels: vec![Level {
                menu: h,
                hwnd: 2,
                state: L_SHOWN,
                first: 0,
            }],
            room: MSG_SCRATCH,
            ..Track::default()
        };
        assert!(next_owner_draw(&mut cpu, &mut tr, 0x1000).is_none());
        assert!(get(user(&mut cpu), h).unwrap().od_queue.is_empty());
    }
}
