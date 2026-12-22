//! CImageList and CListCtrl over COMCTL32's image lists and list view.
//! See fixtures/probe-mfc42-list-image for the Windows 98 SE
//! observations.

use super::super::comctl32::{imagelist, listview};
use super::super::{peek_32, set_last_error};
use super::*;

/// The task kinds: a method that sends one structure to its window, the
/// list control's WM_NCDESTROY, and its destructor.
pub(super) const SEND: u32 = 75;
pub(super) const TEARDOWN: u32 = 76;
pub(super) const DROP: u32 = 77;

const LVM_GETIMAGELIST: u32 = 0x1002;
const LVM_SETIMAGELIST: u32 = 0x1003;
const LVM_GETITEMA: u32 = 0x1005;
const LVM_SETITEMA: u32 = 0x1006;
const LVM_INSERTITEMA: u32 = 0x1007;
const LVM_INSERTCOLUMNA: u32 = 0x101b;

const LVIF_PARAM: u32 = 4;
const LVCF_FMT: u32 = 1;
const LVCF_WIDTH: u32 = 2;
const LVCF_TEXT: u32 = 4;
const LVCF_SUBITEM: u32 = 8;

/// CObject's GetRuntimeClass, for the table a destroyed object keeps.
const OBJECT_CLASS: &str = "ObjectClass";

// The private data in ListTables: the heads of the two handle maps, the
// tables of CImageList and CTempImageList, the latter's descriptor and
// name, the map entries of CListCtrl and its virtual table.
const PERMANENT: u32 = 0;
const TEMPORARY: u32 = 4;
const IMAGE_TABLE: u32 = 8;
const TEMP_TABLE: u32 = 16;
const TEMP_CLASS: u32 = 24;
const TEMP_NAME: u32 = 48;
const TEMP_CLASS_NAME: &[u8] = b"CTempImageList\0";
const ENTRIES: u32 = 64;
const LIST_TABLE: u32 = 112;
const LIST_SLOTS: u32 = 48;
pub(super) const TABLES_SIZE: u32 = LIST_TABLE + LIST_SLOTS * 4;

fn image_class() -> u32 {
    stubs::var_address(index(), 52)
}
fn list_map() -> u32 {
    stubs::var_address(index(), 53)
}
fn tables() -> u32 {
    stubs::var_address(index(), 54)
}
/// A map's head for `find_node`, `link` and `forget_node`, which count
/// from the DLL's state.
fn map(head: u32) -> u32 {
    tables() + head - state()
}

/// The words of the exported message map and of the private tables, with
/// the functions' addresses from `resolve`.
fn words(resolve: impl Fn(&str) -> Option<u32>) -> Option<[(u32, u32); 15]> {
    const WM_NCDESTROY: u32 = user32::message::WM_NCDESTROY;
    let tables = tables();
    let class = tables + TEMP_CLASS;
    Some([
        (list_map(), resolve("DialogParentMap")?),
        (list_map() + 4, tables + ENTRIES),
        (tables + IMAGE_TABLE, resolve("ImageListClass")?),
        (tables + IMAGE_TABLE + 4, resolve("DeleteImageList")?),
        (tables + TEMP_TABLE, resolve("TempImageListClass")?),
        (tables + TEMP_TABLE + 4, resolve("DeleteImageList")?),
        (class, tables + TEMP_NAME),
        (class + 4, 8),
        (class + 8, 0xffff),
        (class + 12, resolve("CreateTempImageList")?),
        (class + 16, resolve("ImageListClass")?),
        // ON_WM_NCDESTROY. Its signature takes no arguments.
        (tables + ENTRIES, WM_NCDESTROY),
        (tables + ENTRIES + 16, 12),
        (tables + ENTRIES + 20, resolve("ListNcDestroy")?),
        (state() + DROPPED_OBJECT_TABLE, resolve(OBJECT_CLASS)?),
    ])
}

/// Fills them in as the DLL loads. A program can read the exports before
/// it calls anything here.
pub(super) fn init(bus: &mut crate::bus::Bus, process: &mut crate::win32::Process) -> Option<()> {
    let words = words(|name| {
        let api = APIS.iter().position(|a| a.name == name)?;
        Some(super::super::stub_tables::address_for_new(
            bus,
            index(),
            api,
        ))
    })?;
    for (at, word) in words {
        process.memory.write_32(bus, at, word)?;
    }
    process
        .memory
        .write(bus, tables() + TEMP_NAME, TEMP_CLASS_NAME)
}

/// Fills them in for a program in a state that an older build saved, which
/// loaded the DLL without them.
pub(super) fn ensure(cpu: &mut Cpu) {
    if get(cpu, list_map()) != 0 {
        return;
    }
    let words = words(|name| Some(address(cpu, name)));
    for (at, word) in words.into_iter().flatten() {
        put(cpu, at, word);
    }
    cpu.bus
        .guest_write_bytes(tables() + TEMP_NAME, TEMP_CLASS_NAME);
}

fn create(cpu: &mut Cpu, table: u32) -> Option<u32> {
    ensure(cpu);
    let obj = msvcrt::heap_alloc(cpu, 8)?;
    put(cpu, obj, tables() + table);
    put(cpu, obj + 4, 0);
    Some(obj)
}
pub(super) fn create_image_list(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    create(cpu, IMAGE_TABLE)
}
pub(super) fn create_temporary(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    create(cpu, TEMP_TABLE)
}
pub(super) fn temporary_class(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(tables() + TEMP_CLASS)
}

pub(super) fn image_ctor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    ensure(cpu);
    let obj = cpu.ecx();
    put(cpu, obj, tables() + IMAGE_TABLE);
    put(cpu, obj.wrapping_add(4), 0);
    Some(obj)
}

// As CGdiObject::Attach does, this takes a second handle on an object
// that has one, and the first stays mapped to the object.
pub(super) fn image_attach(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let handle = args[0];
    if handle == 0 {
        return Some(0);
    }
    if let Some(node) = find_node(cpu, map(PERMANENT), handle) {
        put(cpu, node.wrapping_add(4), obj);
    } else {
        let node = msvcrt::heap_alloc(cpu, 12)?;
        link(cpu, map(PERMANENT), node, obj, handle);
    }
    put(cpu, obj.wrapping_add(4), handle);
    set_last_error(cpu, 0);
    Some(1)
}

pub(super) fn image_from_handle(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0];
    // Finding the maps clears last error, for a null handle too.
    set_last_error(cpu, 0);
    if handle == 0 {
        return Some(0);
    }
    if let Some(node) = find_node(cpu, map(PERMANENT), handle) {
        return Some(get(cpu, node.wrapping_add(4)));
    }
    let obj = if let Some(node) = find_node(cpu, map(TEMPORARY), handle) {
        get(cpu, node.wrapping_add(4))
    } else {
        // The wrapper shares its node's allocation, as in `from_handle`.
        ensure(cpu);
        let node = msvcrt::heap_alloc(cpu, 12 + 8)?;
        put(cpu, node + 12, tables() + TEMP_TABLE);
        link(cpu, map(TEMPORARY), node, node + 12, handle);
        node + 12
    };
    put(cpu, obj.wrapping_add(4), handle);
    Some(obj)
}

/// Frees the temporary wrappers at idle time. The image lists stay.
pub(super) fn clear_temporaries(cpu: &mut Cpu) {
    let head = tables() + TEMPORARY;
    // A state saved by a build without these tables may have no memory here.
    let Some(mut node) = peek_32(cpu, head).filter(|&node| node != 0) else {
        return;
    };
    put(cpu, head, 0);
    let mut seen = std::collections::HashSet::new();
    while node != 0 && seen.insert(node) {
        let next = get(cpu, node);
        msvcrt::heap_free(cpu, node);
        node = next;
    }
}

// Even an object that another wrapper has replaced in the map destroys
// the image list, and takes the newer object's entry with it.
pub(super) fn image_dtor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let handle = get(cpu, obj.wrapping_add(4));
    if handle != 0 {
        if let Some(node) = find_node(cpu, map(PERMANENT), handle) {
            forget_node(cpu, map(PERMANENT), node);
        }
        put(cpu, obj.wrapping_add(4), 0);
        imagelist::destroy(cpu, handle);
        set_last_error(cpu, 0);
    }
    put(cpu, obj, state() + DROPPED_OBJECT_TABLE);
    Some(0)
}
pub(super) fn delete_image_list(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    image_dtor(cpu, &[])?;
    if args[0] & 1 != 0 {
        msvcrt::heap_free(cpu, obj);
    }
    Some(obj)
}

pub(super) fn message_map(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    ensure(cpu);
    Some(list_map())
}

/// Sends `msg` with a structure on the stack. The structure's words
/// come after the window, the message and wParam.
pub(super) fn send(cpu: &mut Cpu, msg: u32, wp: u32, words: &[u32]) -> Option<u32> {
    let window = hwnd(cpu, cpu.ecx());
    let mut vars = vec![SEND, window, msg, wp];
    vars.extend_from_slice(words);
    task::start(cpu, task::MFC42, vars, words.len() as u32 * 4)
}

/// The order of LVITEMA's fields.
struct Item {
    mask: u32,
    item: u32,
    sub: u32,
    state: u32,
    state_mask: u32,
    text: u32,
    image: u32,
    param: u32,
}
impl Item {
    fn send(&self, cpu: &mut Cpu, msg: u32) -> Option<u32> {
        // cchTextMax and iIndent stay 0.
        let words = [
            self.mask,
            self.item,
            self.sub,
            self.state,
            self.state_mask,
            self.text,
            0,
            self.image,
            self.param,
            0,
        ];
        send(cpu, msg, 0, &words)
    }
}

// A missing item leaves the zero that the structure held.
pub(super) fn item_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Item {
        mask: LVIF_PARAM,
        item: args[0],
        sub: 0,
        state: 0,
        state_mask: 0,
        text: 0,
        image: 0,
        param: 0,
    }
    .send(cpu, LVM_GETITEMA)
}
pub(super) fn insert_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Item {
        mask: args[0],
        item: args[1],
        sub: 0,
        text: args[2],
        state: args[3],
        state_mask: args[4],
        image: args[5],
        param: args[6],
    }
    .send(cpu, LVM_INSERTITEMA)
}
pub(super) fn set_item(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Item {
        item: args[0],
        sub: args[1],
        mask: args[2],
        text: args[3],
        image: args[4],
        state: args[5],
        state_mask: args[6],
        param: args[7],
    }
    .send(cpu, LVM_SETITEMA)
}
// A width or subitem of -1 leaves the field out of the mask.
pub(super) fn insert_column(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[column, text, format, width, sub] = args else {
        return Some(u32::MAX);
    };
    let mut mask = LVCF_FMT | LVCF_TEXT;
    if width != u32::MAX {
        mask |= LVCF_WIDTH;
    }
    if sub != u32::MAX {
        mask |= LVCF_SUBITEM;
    }
    let words = [mask, format, width, text, 0, sub, 0, 0];
    send(cpu, LVM_INSERTCOLUMNA, column, &words)
}

/// Whether WM_NCDESTROY goes through the object's message map first. A
/// control that DDX attached in a modal dialog has its map asked only
/// when its window is a list view.
pub(super) fn has_teardown(cpu: &mut Cpu, window: u32) -> bool {
    let table = get(cpu, cpu.ecx());
    get(cpu, table.wrapping_add(12 * 4)) != 0
        && (created_node(cpu, window).is_some() || listview::exists(cpu, window))
}

/// CListCtrl's own WM_NCDESTROY method, for a program that calls it out
/// of the exported map. The window's messages take `step`'s way.
pub(super) fn nc_destroy(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let [_, wp, lp] = messages::last_message(cpu);
    window_proc(cpu, &[user32::message::WM_NCDESTROY, wp, lp])
}

/// The first seven variables are those of NC_DESTROY, which takes over
/// at the end. Then come the image list being looked at and the maps
/// already searched.
const LIST: usize = 7;
const FIRST_MAP: usize = 8;

fn next_list(cpu: &mut Cpu, t: &mut Task) -> Next {
    let i = t.var(LIST);
    if i < 3 {
        return Next::call(
            user32::address_of(cpu, "SendMessageA"),
            &[t.var(4), LVM_GETIMAGELIST, i, 0],
            2,
        );
    }
    destroy(cpu, t)
}
fn destroy(cpu: &mut Cpu, t: &mut Task) -> Next {
    t.vars.truncate(LIST);
    t.set(0, NC_DESTROY);
    t.step = 0;
    super::step(cpu, t, 0)
}

pub(super) fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let obj = t.var(1);
    match (t.var(0), t.step) {
        (SEND, 0) => {
            for (i, &word) in t.vars[4..].iter().enumerate() {
                put(cpu, t.scratch + i as u32 * 4, word);
            }
            Next::call(
                user32::address_of(cpu, "SendMessageA"),
                &[obj, t.var(2), t.var(3), t.scratch],
                1,
            )
        }
        (SEND, _) if t.var(2) == LVM_GETITEMA => Next::Done(get(cpu, t.scratch + 32)),
        (SEND, _) => Next::Done(value),
        // The list view destroys its image lists with itself. CListCtrl
        // first takes away those that belong to a permanent CImageList,
        // whose destructor destroys them.
        (TEARDOWN, 0) => {
            t.set(LIST, 0);
            member(cpu, obj, 12, &[], 1)
        }
        (TEARDOWN, 1) if value == list_map() => next_list(cpu, t),
        (TEARDOWN, 1) => {
            if value == 0 || t.vars[FIRST_MAP..].contains(&value) || t.vars.len() >= 256 {
                return destroy(cpu, t);
            }
            let base = get(cpu, value);
            if base == 0 || cpu.bus.guest_faulted() {
                return destroy(cpu, t);
            }
            t.vars.push(value);
            Next::call(base, &[], 1)
        }
        (TEARDOWN, 2) => {
            let i = t.var(LIST);
            t.set(LIST, i + 1);
            if value != 0 && find_node(cpu, map(PERMANENT), value).is_some() {
                return Next::call(
                    user32::address_of(cpu, "SendMessageA"),
                    &[t.var(4), LVM_SETIMAGELIST, i, 0],
                    3,
                );
            }
            next_list(cpu, t)
        }
        (TEARDOWN, _) => next_list(cpu, t),
        (DROP, 0) => Next::call(user32::address_of(cpu, "DestroyWindow"), &[t.var(2)], 1),
        (DROP, _) => {
            put(cpu, obj.wrapping_add(32), 0);
            put(cpu, obj, state() + DROPPED_OBJECT_TABLE);
            set_last_error(cpu, 0);
            Next::Done(0)
        }
        _ => Next::Done(value),
    }
}

// The base destructor destroys the window while the object is a stock
// CListCtrl, so the map above still applies.
pub(super) fn list_dtor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    ensure(cpu);
    let table = tables() + LIST_TABLE;
    let base = window_table(cpu);
    for slot in 0..LIST_SLOTS {
        let method = get(cpu, base + slot * 4);
        put(cpu, table + slot * 4, method);
    }
    let map = address(cpu, "CListCtrl_GetMessageMap");
    put(cpu, table + 12 * 4, map);
    drop_window(cpu, table)
}

/// Destroys the window of the control in ECX, which has `table` while it
/// does, and leaves CObject's table.
pub(super) fn drop_window(cpu: &mut Cpu, table: u32) -> Option<u32> {
    let obj = cpu.ecx();
    let window = hwnd(cpu, obj);
    if window != 0 && user32::user(cpu).is_window(window) {
        put(cpu, obj, table);
        return task::start(cpu, task::MFC42, vec![DROP, obj, window], 0);
    }
    put(cpu, obj.wrapping_add(32), 0);
    put(cpu, obj, state() + DROPPED_OBJECT_TABLE);
    Some(0)
}
