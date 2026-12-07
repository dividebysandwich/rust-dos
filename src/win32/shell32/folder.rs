//! The shell's namespace as COM objects: SHGetDesktopFolder's
//! IShellFolder, the folders it binds to and their IEnumIDList, as
//! setup programs walk them to fill a tree of folders to install in.
//!
//! The namespace is the desktop (the empty list), with My Computer and
//! the files and folders of the desktop's folder in it; My Computer has
//! the drives, and a drive and its folders have what is on disk. The
//! other folders Windows 98 shows on the desktop (the Recycle Bin,
//! Network Neighborhood) aren't in it.
//!
//! An object keeps its state in its interface's block, after com.rs's
//! header: a folder its reference count and the address of its
//! absolute item ID list, an enumerator its count, the list of the
//! items it gives and how far it has got. The lists are in the task
//! allocator, so a saved state holds all of it.

use super::folders;
use super::pidl::{
    self, CLSID_MY_COMPUTER, Item, PT_FOLDER, PT_GUID, PT_VALUE, item_drive, item_name,
};
use crate::cpu::Cpu;
use crate::win32::com::{
    self, E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, E_OUTOFMEMORY, E_POINTER, Guid, IID_IUNKNOWN,
    S_FALSE, S_OK,
};
use crate::win32::kernel32::files::{self, FindEntry};
use crate::win32::ole32;

/// The vtables, by their places in SHELL32's (mod.rs).
pub const SHELL_FOLDER: usize = 2;
pub const ENUM_ID_LIST: usize = 3;

const IID_ISHELLFOLDER: Guid = Guid::new(0x0002_14E6, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IENUMIDLIST: Guid = Guid::new(0x0002_14F2, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

const E_FAIL: u32 = 0x8000_4005;
/// HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND).
const E_FILE_NOT_FOUND: u32 = 0x8007_0002;

/// Where the state is in an interface's block.
const REFS: u32 = com::HEADER;
const LIST: u32 = com::HEADER + 4;
const OFFSET: u32 = com::HEADER + 8;

/// EnumObjects' flags.
const SHCONTF_FOLDERS: u32 = 0x20;
const SHCONTF_NONFOLDERS: u32 = 0x40;
const SHCONTF_INCLUDEHIDDEN: u32 = 0x80;

/// GetDisplayNameOf's flags.
const SHGDN_INFOLDER: u32 = 0x1;
const SHGDN_FORPARSING: u32 = 0x8000;

/// The attributes GetAttributesOf gives.
const SFGAO_CANCOPY: u32 = 0x1;
const SFGAO_CANMOVE: u32 = 0x2;
const SFGAO_CANLINK: u32 = 0x4;
const SFGAO_CANRENAME: u32 = 0x10;
const SFGAO_CANDELETE: u32 = 0x20;
const SFGAO_HASPROPSHEET: u32 = 0x40;
const SFGAO_DROPTARGET: u32 = 0x100;
const SFGAO_LINK: u32 = 0x1_0000;
const SFGAO_READONLY: u32 = 0x4_0000;
const SFGAO_GHOSTED: u32 = 0x8000;
const SFGAO_REMOVABLE: u32 = 0x200_0000;
const SFGAO_FILESYSANCESTOR: u32 = 0x1000_0000;
const SFGAO_FOLDER: u32 = 0x2000_0000;
const SFGAO_FILESYSTEM: u32 = 0x4000_0000;
const SFGAO_HASSUBFOLDER: u32 = 0x8000_0000;

/// STRRET's type for a string in the STRRET itself, and its room.
const STRRET_CSTR: u32 = 2;
const STRRET_SIZE: usize = 260;

/// DOS's attributes.
const ATTR_READONLY: u16 = 0x1;
const ATTR_HIDDEN: u16 = 0x2;
const ATTR_DIRECTORY: u16 = 0x10;

/// SHGetDesktopFolder(out): the desktop's IShellFolder.
pub fn sh_get_desktop_folder(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let out = args[0];
    if out == 0 {
        return Some(E_INVALIDARG);
    }
    let result = new_folder(cpu, &[]);
    com::write_out(cpu, out, result.unwrap_or(0));
    Some(if result.is_some() {
        S_OK
    } else {
        E_OUTOFMEMORY
    })
}

/// A new IShellFolder of the folder `items` names, with one reference.
fn new_folder(cpu: &mut Cpu, items: &[Item]) -> Option<u32> {
    let list = pidl::alloc_items(cpu, items);
    if list == 0 {
        return None;
    }
    let Some(this) = com::new_interface(cpu, super::dll_index(), SHELL_FOLDER, 0, 8) else {
        ole32::task_free(cpu, list);
        return None;
    };
    cpu.bus.guest_write_32(this + REFS, 1);
    cpu.bus.guest_write_32(this + LIST, list);
    Some(this)
}

/// Whether `this` is an interface of the vtable `vtable` of SHELL32's.
fn is(cpu: &mut Cpu, this: u32, vtable: usize) -> bool {
    com::interface_of(cpu, super::dll_index(), this).is_some_and(|(v, _)| v == vtable)
}

/// The folder `this` names, if it is a folder.
fn folder_items(cpu: &mut Cpu, this: u32) -> Option<Vec<Item>> {
    if !is(cpu, this, SHELL_FOLDER) {
        return None;
    }
    let list = cpu.bus.guest_read_32(this + LIST);
    pidl::read(cpu, list)
}

/// QueryInterface of either object: IUnknown and its own interface.
fn query(cpu: &mut Cpu, args: &[u32], vtable: usize, iid_own: Guid) -> u32 {
    let [this, iid, out] = args[..] else {
        return E_INVALIDARG;
    };
    if !is(cpu, this, vtable) {
        return E_INVALIDARG;
    }
    if out == 0 {
        return E_POINTER;
    }
    match Guid::read(cpu, iid) {
        Some(g) if g == IID_IUNKNOWN || g == iid_own => {
            add_ref(cpu, &[this]);
            com::write_out(cpu, out, this);
            S_OK
        }
        _ => {
            com::write_out(cpu, out, 0);
            E_NOINTERFACE
        }
    }
}

/// IShellFolder::QueryInterface(this, iid, out).
pub fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(query(cpu, args, SHELL_FOLDER, IID_ISHELLFOLDER))
}

/// IEnumIDList::QueryInterface(this, iid, out).
pub fn enum_query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(query(cpu, args, ENUM_ID_LIST, IID_IENUMIDLIST))
}

/// AddRef of either object.
pub fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if !is(cpu, this, SHELL_FOLDER) && !is(cpu, this, ENUM_ID_LIST) {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + REFS) + 1;
    cpu.bus.guest_write_32(this + REFS, refs);
    Some(refs)
}

/// Release of either object: at no references, its list and its block
/// go back to their heaps.
pub fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if !is(cpu, this, SHELL_FOLDER) && !is(cpu, this, ENUM_ID_LIST) {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + REFS).saturating_sub(1);
    cpu.bus.guest_write_32(this + REFS, refs);
    if refs == 0 {
        let list = cpu.bus.guest_read_32(this + LIST);
        if list != 0 {
            ole32::task_free(cpu, list);
        }
        com::free_interface(cpu, this);
    }
    Some(refs)
}

/// The Unicode string at `at` as ANSI.
fn wide_at(cpu: &mut Cpu, at: u32) -> Option<String> {
    let mut units = Vec::new();
    loop {
        let p = at + 2 * units.len() as u32;
        if units.len() > 0x8000 || !cpu.bus.guest_probe(p, 2, false) {
            return None;
        }
        match cpu.bus.guest_read_16(p) {
            0 => break,
            c => units.push(c),
        }
    }
    let bytes = crate::win32::nls::ansi(cpu).encode(&units);
    Some(crate::dosstr::from_bytes(&bytes))
}

/// IShellFolder::ParseDisplayName(this, hwnd, bind context, name,
/// eaten, out, attributes): the list, from this folder, of the file or
/// folder a path names: a full one ("C:\GAMES"), or one in this folder
/// if it is on disk; or of My Computer by its "::{CLSID}" name on the
/// desktop. Its attributes too, those asked for, when `attributes`
/// isn't NULL.
pub fn parse_display_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, _, _, name, eaten, out, attributes] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(own) = folder_items(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if out == 0 || name == 0 {
        return Some(E_INVALIDARG);
    }
    com::write_out(cpu, out, 0);
    let Some(text) = wide_at(cpu, name) else {
        return Some(E_INVALIDARG);
    };
    let (under, items) = match parse_name(cpu, &own, &text) {
        Ok(lists) => lists,
        Err(code) => return Some(code),
    };
    let list = pidl::alloc_items(cpu, &under);
    if list == 0 {
        return Some(E_OUTOFMEMORY);
    }
    com::write_out(cpu, out, list);
    if eaten != 0 {
        let units = text.chars().count() as u32;
        com::write_out(cpu, eaten, units);
    }
    if attributes != 0 && cpu.bus.guest_probe(attributes, 4, true) {
        let asked = cpu.bus.guest_read_32(attributes);
        let (parent, last) = items.split_at(items.len() - 1);
        let attr = item_attributes(cpu, parent, &last[0], asked);
        cpu.bus.guest_write_32(attributes, attr & asked);
    }
    Some(S_OK)
}

/// The lists of what the name `text` names: from the folder `own`, and
/// from the desktop; or the HRESULT when it names nothing in `own`.
fn parse_name(cpu: &mut Cpu, own: &[Item], text: &str) -> Result<(Vec<Item>, Vec<Item>), u32> {
    // A name with wildcards names no one file or folder.
    if text.contains(['*', '?']) {
        return Err(E_INVALIDARG);
    }
    // My Computer by the name GetDisplayNameOf gives it for parsing.
    if let Some(clsid) = text.strip_prefix("::") {
        return match Guid::parse(clsid) {
            Some(g) if g == CLSID_MY_COMPUTER && own.is_empty() => {
                let items = vec![pidl::guid_item(PT_GUID, &g)];
                Ok((items.clone(), items))
            }
            _ => Err(E_FILE_NOT_FOUND),
        };
    }
    let (full, absolute) = match text.as_bytes() {
        // "C:" alone is the drive's root, as Explorer takes it, and not
        // the drive's current folder.
        [letter, b':'] if letter.is_ascii_alphabetic() => (format!("{text}\\"), true),
        [letter, b':', ..] if letter.is_ascii_alphabetic() => (text.to_string(), true),
        _ => {
            let dir = path_of(cpu, own).ok_or(E_INVALIDARG)?;
            (format!("{}\\{}", dir.trim_end_matches('\\'), text), false)
        }
    };
    let items = pidl::from_path(cpu, &full, false).ok_or(E_FILE_NOT_FOUND)?;
    // A full path keeps the desktop's list, through My Computer; a name
    // in a folder gives the part under it, and one elsewhere isn't in it.
    if own.is_empty() && absolute {
        return Ok((items.clone(), items));
    }
    let start = start_under(cpu, own, &items).ok_or(E_INVALIDARG)?;
    Ok((items[start..].to_vec(), items))
}

/// Where the part of the list `items` (from the desktop, through My
/// Computer) under the folder `own` starts, if there is one: after
/// `own`'s items, or, for the desktop and the folders in its folder,
/// whose lists don't go through My Computer, after the folders on the
/// way to the same path on disk.
fn start_under(cpu: &mut Cpu, own: &[Item], items: &[Item]) -> Option<usize> {
    let same = |(a, b): (&Item, &Item)| pidl::same_item(a, b);
    if !own.is_empty() && items.len() > own.len() && own.iter().zip(items).all(same) {
        return Some(own.len());
    }
    let path = path_of(cpu, own)?;
    let dir = path.trim_end_matches('\\');
    (1..items.len()).find(|&k| {
        path_of(cpu, &items[..k])
            .is_some_and(|p| p.trim_end_matches('\\').eq_ignore_ascii_case(dir))
    })
}

/// The path on disk of the list `items`, if it names one.
fn path_of(cpu: &mut Cpu, items: &[Item]) -> Option<String> {
    let desktop = folders::desktop(cpu);
    pidl::path_of(items, &desktop)
}

/// DOS's attributes of a file or folder item.
fn item_attr(item: &[u8]) -> Option<u16> {
    match item.first() {
        Some(&(PT_FOLDER | PT_VALUE)) if item.len() >= 12 => {
            Some(u16::from_le_bytes([item[10], item[11]]))
        }
        _ => None,
    }
}

/// Whether an item is My Computer's.
fn is_my_computer(item: &[u8]) -> bool {
    pidl::item_guid(item) == Some(CLSID_MY_COMPUTER)
}

/// Whether the list `items` names a folder that can be opened: the
/// desktop, My Computer, a drive there, or a folder on disk, under a
/// drive or in the desktop's folder.
fn is_folder(cpu: &mut Cpu, items: &[Item]) -> bool {
    match items {
        [] => true,
        [first] if is_my_computer(first) => true,
        [first, drive] if is_my_computer(first) => {
            item_drive(drive).is_some_and(|d| cpu.bus.disk.is_mounted(d as u8 - b'A'))
        }
        _ => {
            let last = items.last().expect("items isn't empty");
            item_attr(last).is_some_and(|a| a & ATTR_DIRECTORY != 0)
                && path_of(cpu, items)
                    .is_some_and(|p| files::attributes(cpu, &p).is_ok_and(|a| a & 0x10 != 0))
        }
    }
}

/// The entries of the folder `path` the flags ask for, without "." and
/// "..", in the order the disk gives them.
fn disk_entries(cpu: &mut Cpu, path: &str, flags: u32) -> Vec<FindEntry> {
    let entries = files::find(cpu, path, "*.*").unwrap_or_default();
    entries
        .into_iter()
        .filter(|e| e.name != "." && e.name != "..")
        .filter(|e| flags & SHCONTF_INCLUDEHIDDEN != 0 || e.attributes & ATTR_HIDDEN as u32 == 0)
        .filter(|e| {
            let wanted = if e.attributes & ATTR_DIRECTORY as u32 != 0 {
                SHCONTF_FOLDERS
            } else {
                SHCONTF_NONFOLDERS
            };
            flags & wanted != 0
        })
        .collect()
}

/// The items in the folder `items` that EnumObjects gives for `flags`.
fn children(cpu: &mut Cpu, items: &[Item], flags: u32) -> Vec<Item> {
    let mut out = Vec::new();
    match items {
        [] => {
            if flags & SHCONTF_FOLDERS != 0 {
                out.push(pidl::guid_item(PT_GUID, &CLSID_MY_COMPUTER));
            }
        }
        [first] if is_my_computer(first) => {
            if flags & SHCONTF_FOLDERS != 0 {
                for d in 0..crate::disk::LASTDRIVE {
                    if cpu.bus.disk.is_mounted(d) {
                        out.push(pidl::drive_item(crate::disk::drive_letter(d)));
                    }
                }
            }
            return out;
        }
        _ => {}
    }
    if let Some(path) = path_of(cpu, items) {
        for entry in disk_entries(cpu, &path, flags) {
            out.push(pidl::file_item(&entry));
        }
    }
    out
}

/// IShellFolder::EnumObjects(this, hwnd, flags, out): an IEnumIDList
/// of what is in the folder now.
pub fn enum_objects(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, _, flags, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(own) = folder_items(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if out == 0 {
        return Some(E_INVALIDARG);
    }
    let found = children(cpu, &own, flags);
    let list = pidl::alloc_items(cpu, &found);
    match new_enum(cpu, list, 0) {
        Some(it) => {
            com::write_out(cpu, out, it);
            Some(S_OK)
        }
        None => {
            com::write_out(cpu, out, 0);
            Some(E_OUTOFMEMORY)
        }
    }
}

/// A new IEnumIDList over the list at `list` (which it then owns), at
/// the byte `offset` of it, with one reference.
fn new_enum(cpu: &mut Cpu, list: u32, offset: u32) -> Option<u32> {
    if list == 0 {
        return None;
    }
    let Some(this) = com::new_interface(cpu, super::dll_index(), ENUM_ID_LIST, 0, 12) else {
        ole32::task_free(cpu, list);
        return None;
    };
    cpu.bus.guest_write_32(this + REFS, 1);
    cpu.bus.guest_write_32(this + LIST, list);
    cpu.bus.guest_write_32(this + OFFSET, offset);
    Some(this)
}

/// The enumerator's list and where it has got: the list's items and
/// the index of the next one.
fn enum_state(cpu: &mut Cpu, this: u32) -> Option<(Vec<Item>, usize)> {
    if !is(cpu, this, ENUM_ID_LIST) {
        return None;
    }
    let list = cpu.bus.guest_read_32(this + LIST);
    let items = pidl::read(cpu, list)?;
    let offset = cpu.bus.guest_read_32(this + OFFSET);
    let mut at = 0u32;
    let next = items
        .iter()
        .take_while(|i| {
            let here = at;
            at += i.len() as u32 + 2;
            here < offset
        })
        .count();
    Some((items, next))
}

/// Move the enumerator to its item `index`.
fn enum_seek(cpu: &mut Cpu, this: u32, items: &[Item], index: usize) {
    let offset: usize = items.iter().take(index).map(|i| i.len() + 2).sum();
    cpu.bus.guest_write_32(this + OFFSET, offset as u32);
}

/// IEnumIDList::Next(this, count, out, fetched): up to `count` new
/// lists of one item each; S_FALSE when there were fewer.
pub fn enum_next(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count, out, fetched] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some((items, next)) = enum_state(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if out == 0 || (count > 1 && fetched == 0) {
        return Some(E_INVALIDARG);
    }
    let mut given = 0u32;
    while given < count && next + (given as usize) < items.len() {
        let item = items[next + given as usize].clone();
        let list = pidl::alloc_items(cpu, &[item]);
        if list == 0 {
            break;
        }
        com::write_out(cpu, out + 4 * given, list);
        given += 1;
    }
    enum_seek(cpu, this, &items, next + given as usize);
    if fetched != 0 {
        com::write_out(cpu, fetched, given);
    }
    Some(if given == count { S_OK } else { S_FALSE })
}

/// IEnumIDList::Skip(this, count).
pub fn enum_skip(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some((items, next)) = enum_state(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let to = (next + count as usize).min(items.len());
    enum_seek(cpu, this, &items, to);
    Some(if to - next == count as usize {
        S_OK
    } else {
        S_FALSE
    })
}

/// IEnumIDList::Reset(this).
pub fn enum_reset(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if !is(cpu, this, ENUM_ID_LIST) {
        return Some(E_INVALIDARG);
    }
    cpu.bus.guest_write_32(this + OFFSET, 0);
    Some(S_OK)
}

/// IEnumIDList::Clone(this, out): another enumerator at the same place.
pub fn enum_clone(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some((items, _)) = enum_state(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if out == 0 {
        return Some(E_POINTER);
    }
    let offset = cpu.bus.guest_read_32(this + OFFSET);
    let list = pidl::alloc_items(cpu, &items);
    match new_enum(cpu, list, offset) {
        Some(it) => {
            com::write_out(cpu, out, it);
            Some(S_OK)
        }
        None => {
            com::write_out(cpu, out, 0);
            Some(E_OUTOFMEMORY)
        }
    }
}

/// IShellFolder::BindToObject(this, list, bind context, iid, out): the
/// IShellFolder of a folder in this one.
pub fn bind_to_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, list, _, iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(mut own) = folder_items(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if out == 0 {
        return Some(E_POINTER);
    }
    com::write_out(cpu, out, 0);
    let relative = match pidl::read(cpu, list) {
        Some(items) if list != 0 && !items.is_empty() => items,
        _ => return Some(E_INVALIDARG),
    };
    match Guid::read(cpu, iid) {
        Some(g) if g == IID_IUNKNOWN || g == IID_ISHELLFOLDER => {}
        _ => return Some(E_NOINTERFACE),
    }
    own.extend(relative);
    if !is_folder(cpu, &own) {
        return Some(E_FAIL);
    }
    match new_folder(cpu, &own) {
        Some(it) => {
            com::write_out(cpu, out, it);
            Some(S_OK)
        }
        None => Some(E_OUTOFMEMORY),
    }
}

/// IShellFolder::BindToStorage, CreateViewObject, GetUIObjectOf and
/// SetNameOf: there are no storages, views, menus or renames.
pub fn not_implemented(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // The out pointer is the last argument of each.
    if let Some(&out) = args.last()
        && out != 0
        && cpu.bus.guest_probe(out, 4, true)
    {
        cpu.bus.guest_write_32(out, 0);
    }
    Some(E_NOTIMPL)
}

/// An item's place among others when they are sorted: My Computer and
/// other CLSIDs, then drives, folders, files, each by name.
fn sort_key(item: &[u8]) -> (u8, String) {
    if let Some(d) = item_drive(item) {
        return (1, d.to_string());
    }
    match item_attr(item) {
        Some(a) => {
            let name = item_name(item).unwrap_or_default();
            let rank = if a & ATTR_DIRECTORY != 0 { 2 } else { 3 };
            (rank, name.to_ascii_lowercase())
        }
        None => (0, String::new()),
    }
}

/// IShellFolder::CompareIDs(this, how, a, b): how two lists from this
/// folder sort, item by item: by name, folders before files; in the
/// code's low word, 0xFFFF for a first, 0 for the same, 1 for b first.
pub fn compare_ids(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, _, a, b] = args[..] else {
        return Some(E_INVALIDARG);
    };
    if folder_items(cpu, this).is_none() {
        return Some(E_INVALIDARG);
    }
    let (Some(a), Some(b)) = (pidl::read(cpu, a), pidl::read(cpu, b)) else {
        return Some(E_INVALIDARG);
    };
    let mut order = std::cmp::Ordering::Equal;
    for (x, y) in a.iter().zip(&b) {
        if pidl::same_item(x, y) {
            continue;
        }
        order = sort_key(x).cmp(&sort_key(y)).then_with(|| x.cmp(y));
        break;
    }
    if order.is_eq() {
        order = a.len().cmp(&b.len());
    }
    Some(match order {
        std::cmp::Ordering::Less => 0xFFFF,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    })
}

/// Whether the folder `path` has a folder in it.
fn has_subfolder(cpu: &mut Cpu, path: &str) -> bool {
    disk_entries(cpu, path, SHCONTF_FOLDERS | SHCONTF_INCLUDEHIDDEN)
        .iter()
        .any(|e| e.attributes & ATTR_DIRECTORY as u32 != 0)
}

/// The attributes of the item `item` of the folder `parent`. Whether a
/// folder has folders in it is looked up only when `asked` has
/// SFGAO_HASSUBFOLDER.
fn item_attributes(cpu: &mut Cpu, parent: &[Item], item: &Item, asked: u32) -> u32 {
    if is_my_computer(item) {
        return SFGAO_FOLDER | SFGAO_FILESYSANCESTOR | SFGAO_HASSUBFOLDER | SFGAO_DROPTARGET;
    }
    if let Some(d) = item_drive(item) {
        let mut attr = SFGAO_FOLDER
            | SFGAO_FILESYSTEM
            | SFGAO_FILESYSANCESTOR
            | SFGAO_HASSUBFOLDER
            | SFGAO_CANLINK
            | SFGAO_HASPROPSHEET
            | SFGAO_DROPTARGET;
        let kind = cpu.bus.disk.drive_kind(d as u8 - b'A');
        if matches!(
            kind,
            Some(crate::disk::DriveKind::Floppy | crate::disk::DriveKind::CdRom)
        ) {
            attr |= SFGAO_REMOVABLE;
        }
        return attr;
    }
    let Some(dos) = item_attr(item) else {
        return 0;
    };
    let mut attr = SFGAO_FILESYSTEM
        | SFGAO_CANCOPY
        | SFGAO_CANMOVE
        | SFGAO_CANLINK
        | SFGAO_CANRENAME
        | SFGAO_CANDELETE
        | SFGAO_HASPROPSHEET;
    if dos & ATTR_READONLY != 0 {
        attr |= SFGAO_READONLY;
    }
    if dos & ATTR_HIDDEN != 0 {
        attr |= SFGAO_GHOSTED;
    }
    if dos & ATTR_DIRECTORY != 0 {
        attr |= SFGAO_FOLDER | SFGAO_FILESYSANCESTOR | SFGAO_DROPTARGET;
        if asked & SFGAO_HASSUBFOLDER != 0 {
            let mut all = parent.to_vec();
            all.push(item.clone());
            if path_of(cpu, &all).is_some_and(|p| has_subfolder(cpu, &p)) {
                attr |= SFGAO_HASSUBFOLDER;
            }
        }
    } else {
        let name = item_name(item).unwrap_or_default();
        if name.to_ascii_lowercase().ends_with(".lnk") {
            attr |= SFGAO_LINK;
        }
    }
    attr
}

/// IShellFolder::GetAttributesOf(this, count, lists, attributes): the
/// attributes asked for that all the items in this folder have.
pub fn get_attributes_of(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, count, lists, inout] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(own) = folder_items(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if inout == 0 || !cpu.bus.guest_probe(inout, 4, true) {
        return Some(E_INVALIDARG);
    }
    let asked = cpu.bus.guest_read_32(inout);
    let mut attr = asked;
    for i in 0..count {
        if !cpu.bus.guest_probe(lists + 4 * i, 4, false) {
            return Some(E_INVALIDARG);
        }
        let at = cpu.bus.guest_read_32(lists + 4 * i);
        let Some(items) = pidl::read(cpu, at) else {
            return Some(E_INVALIDARG);
        };
        // A list of more than one item is under a folder in this one.
        let Some((last, between)) = items.split_last() else {
            continue;
        };
        let mut parent = own.clone();
        parent.extend_from_slice(between);
        attr &= item_attributes(cpu, &parent, last, asked);
    }
    cpu.bus.guest_write_32(inout, attr);
    Some(S_OK)
}

/// The name a list from the desktop has: for parsing, a path on disk or
/// My Computer's CLSID, or with `in_folder` only the last item's part;
/// else the name Explorer shows ("My Computer", "Label (C:)",
/// "3½ Floppy (A:)", a long file name).
fn display_name(cpu: &mut Cpu, items: &[Item], parsing: bool, in_folder: bool) -> Option<String> {
    let Some(last) = items.last() else {
        return Some(if parsing {
            folders::desktop(cpu)
        } else {
            "Desktop".to_string()
        });
    };
    if is_my_computer(last) {
        return Some(if parsing {
            format!("::{}", CLSID_MY_COMPUTER)
        } else {
            "My Computer".to_string()
        });
    }
    if let Some(d) = item_drive(last) {
        if parsing {
            return Some(format!("{}:\\", d));
        }
        let drive = d as u8 - b'A';
        // Windows 98 doesn't read a floppy's label to name it.
        if cpu.bus.disk.drive_kind(drive) == Some(crate::disk::DriveKind::Floppy) {
            return Some(format!("3\u{BD} Floppy ({d}:)"));
        }
        let label = cpu.bus.disk.volume_label(drive).unwrap_or_default();
        return Some(
            format!("{} ({}:)", pretty(label.trim()), d)
                .trim_start()
                .to_string(),
        );
    }
    if parsing && !in_folder {
        return path_of(cpu, items);
    }
    let name = item_name(last)?;
    Some(if parsing { name } else { pretty(&name) })
}

/// A name as Windows 98 shows it, with "Allow all uppercase names" off
/// as it is at first: one in capitals alone has only its first letter
/// so ("WINDOWS" as "Windows"), as PathMakePretty makes it.
fn pretty(name: &str) -> String {
    if name.chars().any(char::is_lowercase) {
        return name.to_string();
    }
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => std::iter::once(first)
            .chain(chars.flat_map(char::to_lowercase))
            .collect(),
        None => String::new(),
    }
}

/// IShellFolder::GetDisplayNameOf(this, list, flags, strret): the name
/// of an item of this folder, in the STRRET.
pub fn get_display_name_of(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, list, flags, strret] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(mut items) = folder_items(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if strret == 0 || !cpu.bus.guest_probe(strret, 4 + STRRET_SIZE, true) {
        return Some(E_INVALIDARG);
    }
    let Some(relative) = pidl::read(cpu, list) else {
        return Some(E_INVALIDARG);
    };
    items.extend(relative);
    let parsing = flags & SHGDN_FORPARSING != 0;
    let in_folder = flags & SHGDN_INFOLDER != 0;
    let Some(name) = display_name(cpu, &items, parsing, in_folder) else {
        return Some(E_FAIL);
    };
    let mut bytes = crate::dosstr::to_bytes(&name);
    bytes.truncate(STRRET_SIZE - 1);
    bytes.push(0);
    cpu.bus.guest_write_32(strret, STRRET_CSTR);
    cpu.bus.guest_write_bytes(strret + 4, &bytes);
    Some(S_OK)
}
