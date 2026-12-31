//! CCheckListBox: a list box that draws a check in front of each item and
//! keeps the check's state with the item. See
//! fixtures/probe-mfc42-check-list.

use super::super::gdi32::{Rect, dc, draw, font};
use super::super::user32::controls::listbox::{
    self, LB_ADDSTRING, LB_ERR, LB_FINDSTRINGEXACT, LB_GETCARETINDEX, LB_GETCOUNT, LB_GETITEMDATA,
    LB_GETITEMHEIGHT, LB_GETSEL, LB_INSERTSTRING, LB_ITEMFROMPOINT, LB_SELECTSTRING, LB_SETCURSEL,
    LB_SETITEMDATA, LB_SETITEMHEIGHT, LB_SETSEL, LBS_EXTENDEDSEL, LBS_HASSTRINGS, LBS_MULTIPLESEL,
    LBS_OWNERDRAWFIXED, LBS_SORT,
};
use super::super::user32::message::{
    WM_COMMAND, WM_COMPAREITEM, WM_CREATE, WM_DELETEITEM, WM_DRAWITEM, WM_KEYDOWN,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MEASUREITEM, WM_SETFONT,
};
use super::super::user32::sysparams::{
    COLOR_BTNFACE, COLOR_BTNSHADOW, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT,
    COLOR_WINDOW, COLOR_WINDOWTEXT, get_sys_color,
};
use super::super::user32::window::WS_DISABLED;
use super::super::user32::{self, paint};
use super::super::{set_last_error, task};
use super::{Cpu, Next, Task, get, hwnd, member, messages, msvcrt, operator_new, put, windows};

const CLICK: u32 = 120;
const KEY: u32 = 121;
const RESIZE: u32 = 122;
const HEIGHT: u32 = 123;
const ADD: u32 = 124;
const SELECT: u32 = 125;
const DRAW: u32 = 126;
const MEASURE: u32 = 127;
const COMPARE: u32 = 128;
const DELETE: u32 = 129;
const BUTTON: u32 = 130;
const LIST_BOX: u32 = 131;
pub(super) const KINDS: std::ops::RangeInclusive<u32> = 120..=131;

/// The object's fields: the text's height and the check's style.
const TEXT_HEIGHT: u32 = 64;
const STYLE: u32 = 68;

/// What an item's data points at: the check, whether the item is enabled,
/// and the program's own data.
const CHECK: u32 = 0;
const ENABLED: u32 = 4;
const DATA: u32 = 8;
const BLOCK: u32 = 12;

const CREATE: u32 = 23;
const DEF_WINDOW_PROC: u32 = 42;
const DRAW_ITEM: u32 = 48;
const MEASURE_ITEM: u32 = 49;
const COMPARE_ITEM: u32 = 50;
const DELETE_ITEM: u32 = 51;
const CHECK_POSITION: u32 = 54;

/// The check's side, and the width that it takes from an item.
const SIDE: i32 = 11;
const COLUMN: i32 = SIDE + 2;
const LEAST_HEIGHT: i32 = SIDE + 1;
/// The notification that a check changed.
const CLBN_CHKCHANGE: u32 = 40;

/// The rows of the tick, from the third of the check's square on, with
/// the leftmost column in the lowest bit.
const TICK: [u16; 7] = [0x100, 0x180, 0x1c4, 0x0ec, 0x07c, 0x038, 0x010];

/// The message map's entries: message, signature and method. MFC takes
/// WM_CREATE first and the list box's messages last.
pub(super) const HANDLERS: [(u32, u32, &str); 14] = [
    (WM_LBUTTONDOWN, 49, "CCheckListBox_OnLButtonDown"),
    (WM_KEYDOWN, 16, "CCheckListBox_OnKeyDown"),
    (WM_CREATE, 9, "CCheckListBox_OnCreate"),
    (WM_LBUTTONDBLCLK, 49, "CCheckListBox_OnLButtonDblClk"),
    (WM_SETFONT, 10, "CCheckListBox_OnSetFont"),
    (LB_ADDSTRING, 10, "CCheckListBox_OnLBAddString"),
    (0x18f, 10, "CCheckListBox_OnLBFindString"),
    (LB_FINDSTRINGEXACT, 10, "CCheckListBox_OnLBFindStringExact"),
    (LB_GETITEMDATA, 10, "CCheckListBox_OnLBGetItemData"),
    (0x189, 10, "CCheckListBox_OnLBGetText"),
    (LB_INSERTSTRING, 10, "CCheckListBox_OnLBInsertString"),
    (LB_SELECTSTRING, 10, "CCheckListBox_OnLBSelectString"),
    (LB_SETITEMDATA, 10, "CCheckListBox_OnLBSetItemData"),
    (LB_SETITEMHEIGHT, 10, "CCheckListBox_OnLBSetItemHeight"),
];

/// The size of the map's entries, with the empty one that ends them.
pub(super) const ENTRIES: u32 = (HANDLERS.len() as u32 + 1) * 24;

fn start(cpu: &mut Cpu, vars: Vec<u32>, scratch: u32) -> Option<u32> {
    task::start(cpu, task::MFC42, vars, scratch)
}

/// The list box's own answer to a message that calls nothing.
fn ask(cpu: &mut Cpu, window: u32, msg: u32, wp: u32, lp: u32) -> u32 {
    listbox::listbox_proc(cpu, &[window, msg, wp, lp]).unwrap_or(0)
}

fn style(cpu: &mut Cpu, window: u32) -> u32 {
    user32::user(cpu).window(window).map_or(0, |w| w.style)
}

fn has_strings(cpu: &mut Cpu, window: u32) -> bool {
    style(cpu, window) & LBS_HASSTRINGS != 0
}

/// The item's block, or 0 for an item that has none or doesn't exist.
fn block(cpu: &mut Cpu, window: u32, item: u32) -> u32 {
    match ask(cpu, window, LB_GETITEMDATA, item, 0) {
        u32::MAX => 0,
        data => data,
    }
}

fn new_block(cpu: &mut Cpu, data: u32) -> Option<u32> {
    let at = operator_new(cpu, &[BLOCK])?;
    for (offset, value) in [(CHECK, 0), (ENABLED, 1), (DATA, data)] {
        put(cpu, at.wrapping_add(offset), value);
    }
    Some(at)
}

/// The item's block, made if it has none. None for no such item.
fn need_block(cpu: &mut Cpu, window: u32, item: u32) -> Option<u32> {
    match ask(cpu, window, LB_GETITEMDATA, item, 0) {
        u32::MAX => None,
        0 => {
            let at = new_block(cpu, 0)?;
            ask(cpu, window, LB_SETITEMDATA, item, at);
            Some(at)
        }
        at => Some(at),
    }
}

fn check_of(cpu: &mut Cpu, window: u32, item: u32) -> u32 {
    match block(cpu, window, item) {
        0 => 0,
        at => get(cpu, at.wrapping_add(CHECK)),
    }
}

fn enabled(cpu: &mut Cpu, window: u32, item: u32) -> bool {
    match block(cpu, window, item) {
        0 => true,
        at => get(cpu, at.wrapping_add(ENABLED)) != 0,
    }
}

/// Change a word of the item's block and repaint the item, or only its
/// check. MFC doesn't look at WM_SETREDRAW.
fn change(cpu: &mut Cpu, window: u32, item: u32, field: u32, value: u32) {
    let Some(at) = need_block(cpu, window, item) else {
        return;
    };
    put(cpu, at.wrapping_add(field), value);
    let mut area = listbox::rect_of(cpu, window, item as i32);
    if field == CHECK {
        area.right = area.right.min(area.left + COLUMN);
    }
    paint::invalidate_area(cpu, window, area);
    set_last_error(cpu, 0);
}

pub(super) fn get_check(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    Some(check_of(cpu, window, args[0]))
}

pub(super) fn is_enabled(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    Some(u32::from(enabled(cpu, window, args[0])))
}

pub(super) fn set_check_style(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put(cpu, cpu.ecx().wrapping_add(STYLE), args[0]);
    Some(0)
}

pub(super) fn set_check(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    change(cpu, window, args[0], CHECK, args[1]);
    Some(0)
}

pub(super) fn enable(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    change(cpu, window, args[0], ENABLED, args[1]);
    Some(0)
}

/// CCheckListBox::OnGetCheckPosition(result, item, check): the check stays
/// where it is.
pub(super) fn check_position(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    for i in 0..4 {
        put(cpu, args[0].wrapping_add(i * 4), args[5 + i as usize]);
    }
    Some(args[0])
}

/// The lowest item: the font's height for a list of strings with items of
/// one height, and never less than the check needs.
fn least_height(cpu: &mut Cpu, obj: u32) -> i32 {
    let window = hwnd(cpu, obj);
    let both = LBS_HASSTRINGS | LBS_OWNERDRAWFIXED;
    if style(cpu, window) & both == both
        && let Some(height) = listbox::text_height(cpu, window)
    {
        put(cpu, obj.wrapping_add(TEXT_HEIGHT), height as u32);
    }
    LEAST_HEIGHT.max(get(cpu, obj.wrapping_add(TEXT_HEIGHT)) as i32)
}

/// CButton::Create(caption, style, rect, parent, id): the virtual Create
/// with the class.
pub(super) fn create_button(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut vars = vec![BUTTON, cpu.ecx()];
    vars.extend_from_slice(args);
    start(cpu, vars, 8)
}

/// CListBox::Create(style, rectangle, parent, id)
/// (fixtures/probe-mfc42-string-list).
pub(super) fn create_list_box(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let mut vars = vec![LIST_BOX, cpu.ecx()];
    vars.extend_from_slice(args);
    start(cpu, vars, 8)
}

// The map's handlers.

pub(super) fn on_create(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    start(cpu, vec![RESIZE, cpu.ecx(), WM_CREATE], 0)
}

pub(super) fn on_set_font(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    start(cpu, vec![RESIZE, cpu.ecx(), WM_SETFONT], 0)
}

pub(super) fn on_button_down(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    start(cpu, vec![CLICK, cpu.ecx(), 0, args[1], args[2], 0], 0)
}

pub(super) fn on_double_click(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    start(cpu, vec![CLICK, cpu.ecx(), 1, args[1], args[2], 0], 0)
}

pub(super) fn on_key_down(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    start(cpu, vec![KEY, cpu.ecx(), args[0]], 0)
}

/// Give a list box's message to the window's own procedure.
fn pass(cpu: &mut Cpu, msg: u32, wp: u32, lp: u32) -> Option<u32> {
    let vars = vec![HEIGHT, cpu.ecx(), msg, wp, lp];
    start(cpu, vars, 0)
}

pub(super) fn on_set_item_height(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let height = least_height(cpu, cpu.ecx()).max(args[1] as i32);
    pass(cpu, LB_SETITEMHEIGHT, args[0], height as u32)
}

pub(super) fn on_add_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    add(cpu, LB_ADDSTRING, args)
}

pub(super) fn on_insert_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    add(cpu, LB_INSERTSTRING, args)
}

/// Without strings, what the program adds is the item's data.
fn add(cpu: &mut Cpu, msg: u32, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    if has_strings(cpu, window) {
        return pass(cpu, msg, args[0], args[1]);
    }
    let at = new_block(cpu, args[1])?;
    start(cpu, vec![ADD, cpu.ecx(), msg, args[0], at], 0)
}

/// The first item from `args[0]` on, or from 0 for -1, that holds the data.
fn find(cpu: &mut Cpu, window: u32, args: &[u32]) -> u32 {
    let count = ask(cpu, window, LB_GETCOUNT, 0, 0) as i32;
    for item in (args[0] as i32).max(0)..count {
        let item = item as u32;
        let at = block(cpu, window, item);
        if at != 0 && get(cpu, at.wrapping_add(DATA)) == args[1] {
            return item;
        }
    }
    LB_ERR as u32
}

pub(super) fn on_find_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    if has_strings(cpu, window) {
        return pass(cpu, 0x18f, args[0], args[1]);
    }
    Some(find(cpu, window, args))
}

/// In a sorted list, MFC lets the list box compare, with data that isn't
/// a block's address, so nothing is found.
pub(super) fn on_find_string_exact(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    if style(cpu, window) & (LBS_HASSTRINGS | LBS_SORT) != 0 {
        return pass(cpu, LB_FINDSTRINGEXACT, args[0], args[1]);
    }
    Some(find(cpu, window, args))
}

pub(super) fn on_select_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    if has_strings(cpu, window) {
        return pass(cpu, LB_SELECTSTRING, args[0], args[1]);
    }
    let item = find(cpu, window, args);
    if item == LB_ERR as u32 {
        return Some(item);
    }
    start(cpu, vec![SELECT, cpu.ecx(), item], 0)
}

pub(super) fn on_get_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    pass(cpu, 0x189, args[0], args[1])
}

pub(super) fn on_get_item_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    Some(match ask(cpu, window, LB_GETITEMDATA, args[0], 0) {
        data @ (0 | u32::MAX) => data,
        at => get(cpu, at.wrapping_add(DATA)),
    })
}

pub(super) fn on_set_item_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    let Some(at) = need_block(cpu, window, args[0]) else {
        return Some(LB_ERR as u32);
    };
    put(cpu, at.wrapping_add(DATA), args[1]);
    Some(ask(cpu, window, LB_SETITEMDATA, args[0], at))
}

/// CCheckListBox::OnChildNotify: the owner-draw messages, with the
/// program's own data in place of the block.
pub(super) fn child_notify(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (kind, scratch) = match args[0] {
        // The program's copy of the structure, the item's rectangle, the
        // check's, and where OnGetCheckPosition puts its result.
        WM_DRAWITEM => (DRAW, 48 + 16),
        WM_MEASUREITEM => (MEASURE, 24),
        WM_COMPAREITEM => (COMPARE, 32),
        WM_DELETEITEM => (DELETE, 20),
        _ => return messages::list_notify(cpu, args),
    };
    if args[2] == 0 {
        return Some(0);
    }
    start(cpu, vec![kind, cpu.ecx(), args[2], args[3]], scratch)
}

fn copy(cpu: &mut Cpu, from: u32, to: u32, words: u32) {
    for i in 0..words {
        let word = get(cpu, from.wrapping_add(i * 4));
        put(cpu, to.wrapping_add(i * 4), word);
    }
}

/// Put the program's data where a structure has a block's address.
fn show_data(cpu: &mut Cpu, field: u32) {
    let at = get(cpu, field);
    if at != 0 && at != u32::MAX {
        // An exact search of a sorted list gives the program's data as if
        // it were a block. On Windows 98 a small number then reads the
        // interrupt vectors, whose words match no item
        // (fixtures/probe-mfc42-check-list).
        let data = if at < 0x1_0000 {
            u32::MAX
        } else {
            get(cpu, at.wrapping_add(DATA))
        };
        put(cpu, field, data);
    }
}

fn color(cpu: &mut Cpu, index: u32) -> u32 {
    get_sys_color(cpu, &[index]).unwrap_or(0)
}

fn fill(cpu: &mut Cpu, hdc: u32, at: u32, r: Rect, index: u32) {
    r.write(cpu, at);
    paint::fill_rect(cpu, &[hdc, at, index + 1]);
}

/// The square, and the tick in it for a state other than 0. State 2 has a
/// gray one on a gray ground.
fn draw_check(cpu: &mut Cpu, hdc: u32, at: u32, r: Rect, check: u32) {
    let third = check == 2;
    fill(cpu, hdc, at, r, COLOR_BTNSHADOW);
    let inner = Rect::new(r.left + 1, r.top + 1, r.right - 1, r.bottom - 1);
    let ground = if third { COLOR_BTNFACE } else { COLOR_WINDOW };
    fill(cpu, hdc, at, inner, ground);
    if check == 0 {
        return;
    }
    let ink = if third {
        COLOR_BTNSHADOW
    } else {
        COLOR_WINDOWTEXT
    };
    let ink = color(cpu, ink);
    for (y, row) in TICK.into_iter().enumerate() {
        for x in (0..SIDE).filter(|x| row >> x & 1 != 0) {
            let point = [hdc, (r.left + x) as u32, (r.top + 2 + y as i32) as u32, ink];
            draw::set_pixel(cpu, &point);
        }
    }
}

/// The colors of an item: its ground and its text.
fn colors(cpu: &mut Cpu, window: u32, item: &DrawItem) -> (u32, u32) {
    let usable = style(cpu, window) & WS_DISABLED == 0 && item.enabled;
    match (usable, item.state & 1 != 0) {
        (false, _) => (COLOR_WINDOW, COLOR_GRAYTEXT),
        (true, true) => (COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT),
        (true, false) => (COLOR_WINDOW, COLOR_WINDOWTEXT),
    }
}

/// What the methods here read of a DRAWITEMSTRUCT.
struct DrawItem {
    item: u32,
    action: u32,
    state: u32,
    hdc: u32,
    rect: Rect,
    enabled: bool,
}

impl DrawItem {
    fn read(cpu: &mut Cpu, window: u32, at: u32) -> Self {
        let item = get(cpu, at.wrapping_add(8));
        Self {
            item,
            action: get(cpu, at.wrapping_add(12)),
            state: get(cpu, at.wrapping_add(16)),
            hdc: get(cpu, at.wrapping_add(24)),
            rect: Rect::read(cpu, at.wrapping_add(28)),
            enabled: enabled(cpu, window, item),
        }
    }

    /// Whether the item itself is drawn, for ODA_DRAWENTIRE and
    /// ODA_SELECT.
    fn whole(&self) -> bool {
        self.item as i32 >= 0 && self.action & 3 != 0
    }
}

/// CCheckListBox::DrawItem: the text and the focus.
pub(super) fn draw_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    let d = DrawItem::read(cpu, window, args[0]);
    if d.whole() {
        let (ground, ink) = colors(cpu, window, &d);
        let (ground, ink) = (color(cpu, ground), color(cpu, ink));
        let text = listbox::item(cpu, window, d.item as i32).map_or(vec![], |i| i.0);
        let was = dc::set_bk_color(cpu, &[d.hdc, ground]).unwrap_or(0);
        let ink_was = dc::set_text_color(cpu, &[d.hdc, ink]).unwrap_or(0);
        let height = get(cpu, cpu.ecx().wrapping_add(TEXT_HEIGHT)) as i32;
        let height = if height == 0 {
            font::metrics(cpu, d.hdc).map_or(0, |m| m.height)
        } else {
            height
        };
        let y = d.rect.top + ((d.rect.height() - height) / 2).max(0);
        // ETO_OPAQUE.
        let pos = (d.rect.left, y);
        font::draw_text(cpu, d.hdc, pos, 2, Some(d.rect), &text, None);
        dc::set_text_color(cpu, &[d.hdc, ink_was]);
        dc::set_bk_color(cpu, &[d.hdc, was]);
    }
    if d.action & 4 != 0 {
        paint::draw_focus_rect(cpu, &[d.hdc, args[0].wrapping_add(28)]);
    }
    Some(0)
}

/// Tell the parent that a check changed.
fn notify(cpu: &mut Cpu, window: u32, step: u16) -> Next {
    let (id, parent) = {
        let user = user32::user(cpu);
        let id = user.window(window).map_or(0, |w| w.id);
        (id, user.parent(window))
    };
    let send = user32::address_of(cpu, "SendMessageA");
    let wp = id & 0xffff | CLBN_CHKCHANGE << 16;
    Next::call(send, &[parent, WM_COMMAND, wp, window], step)
}

/// The state that a click or the space bar gives the item, unless the
/// program changes checks itself.
fn toggled(cpu: &mut Cpu, obj: u32, window: u32, item: u32) -> Option<u32> {
    let style = get(cpu, obj.wrapping_add(STYLE));
    let check = check_of(cpu, window, item);
    match style {
        0 | 3 => Some(check.wrapping_add(1) % 2),
        // The program can have given the item a state past the third.
        6 if check == 3 => Some(0),
        6 => Some(check.wrapping_add(1) % 3),
        _ => None,
    }
}

/// Give the item the state, and in an extended list each selected one that
/// is enabled.
fn set_all(cpu: &mut Cpu, window: u32, item: u32, value: u32) {
    change(cpu, window, item, CHECK, value);
    if style(cpu, window) & LBS_EXTENDEDSEL == 0 {
        return;
    }
    for i in 0..ask(cpu, window, LB_GETCOUNT, 0, 0) {
        if i != item && ask(cpu, window, LB_GETSEL, i, 0) == 1 && enabled(cpu, window, i) {
            change(cpu, window, i, CHECK, value);
        }
    }
}

fn is_selected(cpu: &mut Cpu, window: u32, item: u32) -> bool {
    ask(cpu, window, LB_GETSEL, item, 0) == 1
}

fn click(cpu: &mut Cpu, t: &mut Task) -> Next {
    let window = hwnd(cpu, t.var(1));
    let (double, x, y) = (t.var(2) != 0, t.var(3) as i32, t.var(4) as i32);
    let point = x as u32 & 0xffff | (y as u32) << 16;
    let hit = ask(cpu, window, LB_ITEMFROMPOINT, 0, point);
    if hit >> 16 != 0 {
        return windows::call_default(cpu, t, 9);
    }
    let left = listbox::rect_of(cpu, window, hit as i32).left;
    let on_check = (left..left + COLUMN).contains(&x);
    if !enabled(cpu, window, hit) {
        return if double && !on_check {
            windows::call_default(cpu, t, 9)
        } else {
            Next::Done(0)
        };
    }
    let value = toggled(cpu, t.var(1), window, hit).filter(|_| on_check);
    let Some(value) = value else {
        return windows::call_default(cpu, t, 9);
    };
    let several = style(cpu, window) & (LBS_MULTIPLESEL | LBS_EXTENDEDSEL) != 0;
    if several && is_selected(cpu, window, hit) {
        // The selection stays.
        set_all(cpu, window, hit, value);
        return notify(cpu, window, 9);
    }
    if double {
        t.set(5, hit);
        return windows::call_default(cpu, t, 3);
    }
    change(cpu, window, hit, CHECK, value);
    notify(cpu, window, 2)
}

fn key(cpu: &mut Cpu, t: &mut Task) -> Next {
    const VK_SPACE: u32 = 0x20;
    let (obj, window) = (t.var(1), hwnd(cpu, t.var(1)));
    let item = ask(cpu, window, LB_GETCARETINDEX, 0, 0);
    if t.var(2) != VK_SPACE || (item as i32) < 0 {
        return windows::call_default(cpu, t, 9);
    }
    let Some(value) = toggled(cpu, obj, window, item) else {
        return windows::call_default(cpu, t, 9);
    };
    if !enabled(cpu, window, item) {
        return select(cpu, window, item, false);
    }
    let style = style(cpu, window);
    if style & LBS_EXTENDEDSEL != 0 {
        set_all(cpu, window, item, value);
        return notify(cpu, window, 9);
    }
    // In a list of several, the space bar also changes the selection, and
    // checks only a selected item. The parent gets no LBN_SELCHANGE.
    if style & LBS_MULTIPLESEL != 0 && !is_selected(cpu, window, item) {
        return select(cpu, window, item, true);
    }
    t.set(3, item);
    change(cpu, window, item, CHECK, value);
    notify(cpu, window, 1)
}

/// LB_SETSEL, which a list of one selected item refuses.
fn select(cpu: &mut Cpu, window: u32, item: u32, on: bool) -> Next {
    let send = user32::address_of(cpu, "SendMessageA");
    Next::call(send, &[window, LB_SETSEL, u32::from(on), item], 9)
}

/// The check's column of an item, with its square, and then DrawItem for
/// the rest.
fn draw_step(cpu: &mut Cpu, t: &Task) -> Next {
    let (obj, scratch) = (t.var(1), t.scratch);
    let window = hwnd(cpu, obj);
    let d = DrawItem::read(cpu, window, t.var(2));
    let right = d.rect.left + COLUMN;
    let column = Rect::new(d.rect.left, d.rect.top, right, d.rect.bottom);
    if t.step == 0 && d.whole() {
        let height = ask(cpu, window, LB_GETITEMHEIGHT, d.item, 0) as i32;
        let (x, y) = (d.rect.left + 1, d.rect.top + (height - 9) / 2);
        let square = Rect::new(x, y, x + SIDE, y + SIDE);
        let mut args = vec![scratch + 48];
        for r in [column, square] {
            args.extend([r.left, r.top, r.right, r.bottom].map(|v| v as u32));
        }
        return member(cpu, obj, CHECK_POSITION, &args, 1);
    }
    if t.step == 1 {
        let square = Rect::read(cpu, scratch + 48);
        let (ground, _) = colors(cpu, window, &d);
        fill(cpu, d.hdc, scratch + 48, column, ground);
        let check = check_of(cpu, window, d.item);
        draw_check(cpu, d.hdc, scratch + 48, square, check);
    }
    copy(cpu, t.var(2), scratch, 12);
    put(cpu, scratch + 28, right as u32);
    show_data(cpu, scratch + 44);
    member(cpu, obj, DRAW_ITEM, &[scratch], 2)
}

pub(super) fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let (obj, scratch) = (t.var(1), t.scratch);
    match (t.var(0), t.step) {
        (CLICK, 0) if t.var(2) == 0 => {
            let window = hwnd(cpu, obj);
            Next::call(user32::address_of(cpu, "SetFocus"), &[window], 1)
        }
        (CLICK, 0 | 1) => click(cpu, t),
        (CLICK, 2) => windows::call_default(cpu, t, 9),
        (CLICK, 3) => {
            let window = hwnd(cpu, obj);
            let item = t.var(5);
            match toggled(cpu, obj, window, item) {
                Some(value) => {
                    change(cpu, window, item, CHECK, value);
                    notify(cpu, window, 9)
                }
                None => Next::Done(0),
            }
        }
        (KEY, 0) => key(cpu, t),
        (KEY, 1) => {
            let window = hwnd(cpu, obj);
            if style(cpu, window) & LBS_MULTIPLESEL != 0 {
                return select(cpu, window, t.var(3), false);
            }
            windows::call_default(cpu, t, 9)
        }
        (CLICK | KEY, _) => Next::Done(0),
        (RESIZE, 0) => windows::call_default(cpu, t, 1),
        (RESIZE, 1) => {
            let window = hwnd(cpu, obj);
            // A font changes the height only of items with strings.
            let needs = if t.var(2) == WM_SETFONT {
                LBS_OWNERDRAWFIXED | LBS_HASSTRINGS
            } else {
                LBS_OWNERDRAWFIXED
            };
            if value == u32::MAX || style(cpu, window) & needs != needs {
                return Next::Done(value);
            }
            t.vars.push(value);
            let height = least_height(cpu, obj) as u32;
            let send = user32::address_of(cpu, "SendMessageA");
            Next::call(send, &[window, LB_SETITEMHEIGHT, 0, height], 2)
        }
        (RESIZE, _) => Next::Done(t.var(3)),
        (HEIGHT | ADD, 0) => member(cpu, obj, DEF_WINDOW_PROC, &t.vars[2..5], 1),
        (HEIGHT, _) => Next::Done(value),
        (ADD, _) => {
            if (value as i32) < 0 {
                msvcrt::heap_free(cpu, t.var(4));
            }
            Next::Done(value)
        }
        (SELECT, 0) => {
            let window = hwnd(cpu, obj);
            let send = user32::address_of(cpu, "SendMessageA");
            Next::call(send, &[window, LB_SETCURSEL, t.var(2), 0], 1)
        }
        (SELECT, _) => Next::Done(t.var(2)),
        (DRAW, 0 | 1) => draw_step(cpu, t),
        (MEASURE, 0) => {
            copy(cpu, t.var(2), scratch, 6);
            let height = least_height(cpu, obj) as u32;
            put(cpu, scratch + 16, height);
            show_data(cpu, scratch + 20);
            member(cpu, obj, MEASURE_ITEM, &[scratch], 1)
        }
        (MEASURE, _) => {
            for field in [12, 16] {
                let size = get(cpu, scratch + field);
                put(cpu, t.var(2).wrapping_add(field), size);
            }
            Next::Done(1)
        }
        (COMPARE, 0) => {
            copy(cpu, t.var(2), scratch, 8);
            show_data(cpu, scratch + 16);
            show_data(cpu, scratch + 24);
            member(cpu, obj, COMPARE_ITEM, &[scratch], 1)
        }
        (COMPARE, _) => {
            if t.var(3) != 0 {
                put(cpu, t.var(3), value);
            }
            Next::Done(1)
        }
        (DELETE, 0) => {
            copy(cpu, t.var(2), scratch, 5);
            show_data(cpu, scratch + 16);
            member(cpu, obj, DELETE_ITEM, &[scratch], 1)
        }
        (DELETE, _) => {
            let at = get(cpu, t.var(2).wrapping_add(16));
            if at != 0 && at != u32::MAX {
                msvcrt::heap_free(cpu, at);
            }
            Next::Done(1)
        }
        (BUTTON, 0) => {
            cpu.bus.guest_write_bytes(scratch, b"BUTTON\0");
            let mut args = vec![scratch];
            args.extend_from_slice(&t.vars[2..7]);
            args.push(0);
            member(cpu, obj, CREATE, &args, 1)
        }
        (LIST_BOX, 0) => {
            cpu.bus.guest_write_bytes(scratch, b"LISTBOX\0");
            let mut args = vec![scratch, 0];
            args.extend_from_slice(&t.vars[2..6]);
            args.push(0);
            member(cpu, obj, CREATE, &args, 1)
        }
        // A child without a parent isn't made, and leaves no error.
        (LIST_BOX, _) if value == 0 && t.var(4) == 0 => {
            set_last_error(cpu, 0);
            Next::Done(0)
        }
        (BUTTON | LIST_BOX, _) => Next::Done(value),
        _ => Next::Done(1),
    }
}
