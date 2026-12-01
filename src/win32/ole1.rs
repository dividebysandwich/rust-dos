//! What OLE 1's two libraries share: OLECLI32.DLL, the client's, and
//! OLESVR32.DLL, the server's, talk to each other in DDE messages
//! (#2643). The conversation follows what a probe of ours recorded
//! between Windows 98 SE's two libraries
//! (tests/win32/data/win98-ole1-dde):
//!
//! - The client broadcasts WM_DDE_INITIATE with the class's atom and the
//!   topic "OLEsystem", and the server's window (SrvrWndClass) answers
//!   it. Commands go there in WM_DDE_EXECUTE: StdNewDocument("class",
//!   "document") or StdEditDocument("document") make a document, which
//!   gets a window of its own (DocWndClass).
//! - The client then talks to the document under its name as the topic.
//!   It advises on "/Save" and "/Close" in Native and CF_METAFILEPICT,
//!   one ADVISE at a time, pokes native data, and runs StdShowItem,
//!   StdDoVerbItem and StdCloseDocument.
//! - The server sends the advised data, with fRelease, when the server
//!   program says the document was saved or closed.
//! - Each EXECUTE and ADVISE gets an ACK, 8000h for done and 4000h for a
//!   busy server, after the callbacks the server program gets for it.
//!
//! The commands are one string, each in square brackets, its arguments
//! in parentheses with commas and no blanks, strings in double quotes:
//! `[StdDoVerbItem("",0,TRUE,FALSE)]`.

use crate::cpu::Cpu;
use crate::win32::kernel32;
use crate::win32::user32::{self, ddelparam, message};

pub const OLE_OK: u32 = 0;
pub const OLE_WAIT_FOR_RELEASE: u32 = 1;
pub const OLE_BUSY: u32 = 2;
pub const OLE_ERROR_MEMORY: u32 = 4;
pub const OLE_ERROR_STREAM: u32 = 5;
pub const OLE_ERROR_STATIC: u32 = 6;
pub const OLE_ERROR_BLANK: u32 = 7;
pub const OLE_ERROR_FORMAT: u32 = 12;
pub const OLE_ERROR_OBJECT: u32 = 13;
pub const OLE_ERROR_PROTOCOL: u32 = 15;
pub const OLE_ERROR_ADDRESS: u32 = 16;
pub const OLE_ERROR_NOT_EQUAL: u32 = 17;
pub const OLE_ERROR_HANDLE: u32 = 18;
pub const OLE_ERROR_GENERIC: u32 = 19;
pub const OLE_ERROR_CLASS: u32 = 20;
pub const OLE_ERROR_NOT_EMPTY: u32 = 25;
pub const OLE_ERROR_SIZE: u32 = 26;
pub const OLE_ERROR_NOT_OPEN: u32 = 34;
pub const OLE_ERROR_LAUNCH: u32 = 35;
pub const OLE_ERROR_COMM: u32 = 36;
pub const OLE_ERROR_COMMAND: u32 = 38;
pub const OLE_ERROR_ADVISE_NATIVE: u32 = 41;
pub const OLE_ERROR_POKE_NATIVE: u32 = 44;

/// The notifications of an OLECLIENT's CallBack.
pub const OLE_CHANGED: u32 = 0;
pub const OLE_SAVED: u32 = 1;
pub const OLE_CLOSED: u32 = 2;
pub const OLE_RELEASE: u32 = 5;
pub const OLE_QUERY_RETRY: u32 = 6;

pub const WM_DDE_INITIATE: u32 = 0x3E0;
pub const WM_DDE_TERMINATE: u32 = 0x3E1;
pub const WM_DDE_ADVISE: u32 = 0x3E2;
pub const WM_DDE_UNADVISE: u32 = 0x3E3;
pub const WM_DDE_ACK: u32 = 0x3E4;
pub const WM_DDE_DATA: u32 = 0x3E5;
pub const WM_DDE_REQUEST: u32 = 0x3E6;
pub const WM_DDE_POKE: u32 = 0x3E7;
pub const WM_DDE_EXECUTE: u32 = 0x3E8;

/// An ACK's status: done, and busy.
pub const ACK_DONE: u32 = 0x8000;
pub const ACK_BUSY: u32 = 0x4000;
/// A DDEDATA's flags: the reader frees it, it answers a REQUEST, and it
/// wants an ACK. A DDEADVISE's fAckReq is the same bit.
pub const DDE_RELEASE: u16 = 0x2000;
pub const DDE_RESPONSE: u16 = 0x1000;
pub const DDE_ACK_REQ: u16 = 0x8000;

pub const CF_METAFILEPICT: u32 = 3;

/// The topic of a server's own conversation.
pub const SYSTEM_TOPIC: &str = "OLEsystem";
/// The protocol every OLE 1 object has.
pub const PROTOCOL: &str = "StdFileEditing";

const GMEM_MOVEABLE: u32 = 0x0002;
const GMEM_DDESHARE: u32 = 0x2000;

/// One command of an EXECUTE: its name and its arguments, a string's
/// without its quotes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub name: String,
    pub args: Vec<String>,
}

/// The commands of an EXECUTE's text: each `[name(arg,...)]` or
/// `[name]`. None when the text isn't commands.
pub fn parse_commands(text: &str) -> Option<Vec<Command>> {
    let mut commands = Vec::new();
    let mut rest = text.trim_start();
    while let Some(after) = rest.strip_prefix('[') {
        let (command, tail) = parse_command(after)?;
        commands.push(command);
        rest = tail.trim_start();
    }
    rest.is_empty().then_some(commands)
}

/// One command after its '[': it and what follows its ']'.
fn parse_command(text: &str) -> Option<(Command, &str)> {
    let end = text.find(['(', ']'])?;
    let name = text[..end].trim().to_string();
    let mut rest = &text[end..];
    let mut args = Vec::new();
    if let Some(after) = rest.strip_prefix('(') {
        rest = after;
        loop {
            rest = rest.trim_start();
            if let Some(after) = rest.strip_prefix(')') {
                rest = after;
                break;
            }
            let (arg, after) = match rest.strip_prefix('"') {
                Some(quoted) => {
                    let close = quoted.find('"')?;
                    (quoted[..close].to_string(), &quoted[close + 1..])
                }
                None => {
                    let end = rest.find([',', ')'])?;
                    (rest[..end].trim().to_string(), &rest[end..])
                }
            };
            args.push(arg);
            rest = after.trim_start();
            if let Some(after) = rest.strip_prefix(',') {
                rest = after;
            } else if !rest.starts_with(')') {
                return None;
            }
        }
    }
    let rest = rest.trim_start().strip_prefix(']')?;
    Some((Command { name, args }, rest))
}

/// An argument of a command, for `command`.
pub enum Arg<'a> {
    Text(&'a str),
    Number(u32),
    Bool(bool),
}

/// The text of the command `name` with `args`, as OLECLI32 writes it.
pub fn command(name: &str, args: &[Arg]) -> String {
    let mut text = format!("[{name}");
    if !args.is_empty() {
        let args: Vec<String> = args
            .iter()
            .map(|a| match a {
                Arg::Text(t) => format!("\"{t}\""),
                Arg::Number(n) => n.to_string(),
                Arg::Bool(true) => "TRUE".to_string(),
                Arg::Bool(false) => "FALSE".to_string(),
            })
            .collect();
        text.push('(');
        text.push_str(&args.join(","));
        text.push(')');
    }
    text.push(']');
    text
}

/// Whether a command's argument says TRUE.
pub fn is_true(arg: Option<&String>) -> bool {
    arg.is_some_and(|a| a.eq_ignore_ascii_case("TRUE") || a.parse::<i32>().is_ok_and(|n| n != 0))
}

/// What an advise item asks for: the object's item, and when its data is
/// sent. "/Save" is the whole document's item ("") when it is saved;
/// "item1" the item when it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Event {
    #[default]
    Change,
    Save,
    Close,
    Rename,
}

crate::state_enum!(Event {
    Event::Change,
    Event::Save,
    Event::Close,
    Event::Rename
});

/// The object's item and the event of the advise item `item`. An atom's
/// name can have letters above 7Fh, which take two bytes in a `String`,
/// so the suffix is looked for only where a character starts.
pub fn split_item(item: &str) -> (&str, Event) {
    for (suffix, event) in [
        ("/Change", Event::Change),
        ("/Save", Event::Save),
        ("/Close", Event::Close),
        ("/Rename", Event::Rename),
    ] {
        let Some(start) = item.len().checked_sub(suffix.len()) else {
            continue;
        };
        if item.get(start..).is_some_and(|tail| tail.eq_ignore_ascii_case(suffix)) {
            return (&item[..start], event);
        }
    }
    (item, Event::Change)
}

/// The clipboard format of the name `name` ("Native", "OwnerLink"), as
/// RegisterClipboardFormatA gives it.
pub fn format_id(cpu: &mut Cpu, name: &str) -> u32 {
    user32::init(cpu);
    user32::class::atom(user32::user(cpu), name) as u32
}

/// The name of the global atom `atom`, "" for 0.
pub fn atom_name(cpu: &mut Cpu, atom: u32) -> String {
    kernel32::atom::name_of(cpu, atom as u16).unwrap_or_default()
}

/// A global atom for `name`, counted once more if it is there.
pub fn add_atom(cpu: &mut Cpu, name: &str) -> u32 {
    if name.is_empty() {
        return 0;
    }
    kernel32::atom::add(cpu, name) as u32
}

pub fn delete_atom(cpu: &mut Cpu, atom: u32) {
    if atom != 0 {
        kernel32::atom::delete(cpu, atom as u16);
    }
}

/// Posts `msg` to `to` from `from`, as PostMessageA does: whether it
/// went.
pub fn post(cpu: &mut Cpu, to: u32, msg: u32, from: u32, lp: u32) -> bool {
    message::post_message(cpu, &[to, msg, from, lp]) == Some(1)
}

/// Posts an ACK with `status` and `value` (an item's atom, or the
/// commands' block of an EXECUTE).
pub fn post_ack(cpu: &mut Cpu, to: u32, from: u32, status: u32, value: u32) -> bool {
    let lp = ddelparam::pack(cpu, WM_DDE_ACK, status, value);
    post(cpu, to, WM_DDE_ACK, from, lp)
}

/// The two values of the lParam `lp` of `msg`, as UnpackDDElParam gives
/// them, and frees what it packed.
pub fn unpack(cpu: &mut Cpu, msg: u32, lp: u32) -> (u32, u32) {
    let values = ddelparam::unpack(cpu, msg, lp).unwrap_or((lp & 0xFFFF, lp >> 16));
    ddelparam::free(cpu, msg, lp);
    values
}

/// A moveable block of the running process with `bytes`, for DDE: its
/// handle, or 0 when there is no memory.
pub fn block_of(cpu: &mut Cpu, bytes: &[u8]) -> u32 {
    let handle = kernel32::global_alloc(cpu, GMEM_MOVEABLE | GMEM_DDESHARE, bytes.len() as u32);
    if handle == 0 {
        return 0;
    }
    let Some((at, _)) = kernel32::global_block(cpu, handle) else {
        return 0;
    };
    cpu.bus.guest_write_bytes(at, bytes);
    handle
}

/// The bytes of the running process's block `handle`, or None.
pub fn block_bytes(cpu: &mut Cpu, handle: u32) -> Option<Vec<u8>> {
    if handle == 0 {
        return None;
    }
    kernel32::global_bytes(cpu, handle)
}

/// The text a block holds, up to its first 0.
pub fn block_text(cpu: &mut Cpu, handle: u32) -> Option<String> {
    let bytes = block_bytes(cpu, handle)?;
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    Some(crate::dosstr::from_bytes(&bytes[..end]))
}

/// A DDEDATA block: `flags`, the format, then `value`.
pub fn data_block(cpu: &mut Cpu, flags: u16, format: u32, value: &[u8]) -> u32 {
    let mut bytes = Vec::with_capacity(4 + value.len());
    bytes.extend(flags.to_le_bytes());
    bytes.extend((format as u16).to_le_bytes());
    bytes.extend(value);
    block_of(cpu, &bytes)
}

/// Posts WM_DDE_DATA of `value` in `format` for `item`.
pub fn post_data(
    cpu: &mut Cpu,
    to: u32,
    from: u32,
    item: &str,
    format: u32,
    flags: u16,
    value: &[u8],
) -> bool {
    let block = data_block(cpu, flags, format, value);
    if block == 0 {
        return false;
    }
    let atom = add_atom(cpu, item);
    let lp = ddelparam::pack(cpu, WM_DDE_DATA, block, atom);
    if post(cpu, to, WM_DDE_DATA, from, lp) {
        return true;
    }
    kernel32::global_free(cpu, block);
    delete_atom(cpu, atom);
    false
}

/// The value of data in `format` that a program's block `handle` holds,
/// for a DDEDATA: the block's bytes, or for CF_METAFILEPICT, CF_BITMAP
/// and the other formats whose data is a handle, the handle.
pub fn value_of(cpu: &mut Cpu, format: u32, handle: u32) -> Option<Vec<u8>> {
    if is_handle_format(format) {
        return Some(handle.to_le_bytes().to_vec());
    }
    block_bytes(cpu, handle)
}

/// Whether data in `format` is a handle of its own, not bytes:
/// CF_BITMAP, CF_METAFILEPICT, CF_PALETTE, CF_ENHMETAFILE and their
/// display forms.
pub fn is_handle_format(format: u32) -> bool {
    matches!(format, 2 | 3 | 9 | 0xE | 0x82 | 0x83 | 0x8E)
}

/// Text in the running process's memory, with its 0, in a fixed block:
/// its address, or 0 when there is no memory. `free_text` gives it
/// back.
pub fn text_in(cpu: &mut Cpu, text: &str) -> u32 {
    let mut bytes = crate::dosstr::to_bytes(text);
    bytes.push(0);
    let at = kernel32::global_alloc(cpu, 0, bytes.len() as u32);
    if at != 0 {
        cpu.bus.guest_write_bytes(at, &bytes);
    }
    at
}

/// Bytes in the running process's memory, in a fixed block: its
/// address, or 0.
pub fn bytes_in(cpu: &mut Cpu, bytes: &[u8]) -> u32 {
    let at = kernel32::global_alloc(cpu, 0, bytes.len().max(4) as u32);
    if at != 0 {
        cpu.bus.guest_write_bytes(at, bytes);
    }
    at
}

pub fn free_fixed(cpu: &mut Cpu, at: u32) {
    if at != 0 {
        kernel32::global_free(cpu, at);
    }
}

/// The program's text at `at`, None if it can't be read.
pub fn string_at(cpu: &mut Cpu, at: u32) -> Option<String> {
    if at == 0 {
        return None;
    }
    let bytes = cpu.bus.guest_read_asciiz(at, 0x1_0000);
    if cpu.bus.guest_faulted() {
        cpu.bus.guest_fault = None;
        return None;
    }
    Some(crate::dosstr::from_bytes(&bytes))
}

/// The dword at the program's `at`, None if it can't be read.
pub fn read(cpu: &mut Cpu, at: u32) -> Option<u32> {
    if at == 0 || !cpu.bus.guest_probe(at, 4, false) {
        cpu.bus.guest_fault = None;
        return None;
    }
    Some(cpu.bus.guest_read_32(at))
}

/// Writes `value` to the program's `at`: false if it can't be written.
pub fn write(cpu: &mut Cpu, at: u32, value: u32) -> bool {
    if at == 0 || !cpu.bus.guest_probe(at, 4, true) {
        cpu.bus.guest_fault = None;
        return false;
    }
    cpu.bus.guest_write_32(at, value);
    true
}

/// The function at `slot` (a byte offset) of the table that the
/// program's structure `object` points to first: 0 when it can't be
/// read.
pub fn method(cpu: &mut Cpu, object: u32, slot: u32) -> u32 {
    read(cpu, object)
        .and_then(|table| read(cpu, table.wrapping_add(slot)))
        .unwrap_or(0)
}

/// A hidden window of the running thread of class `class`, whose
/// procedure is `proc`: its handle, or 0.
pub fn hidden_window(cpu: &mut Cpu, class: &str, proc: u32) -> u32 {
    user32::init(cpu);
    let (tid, pid) = (user32::current_tid(cpu), user32::current_pid(cpu));
    let window = user32::window::Window {
        tid,
        pid,
        ..Default::default()
    };
    user32::window::new_hidden(user32::user(cpu), class, proc, window)
}

/// Destroys a hidden window that `hidden_window` made.
pub fn destroy_window(cpu: &mut Cpu, hwnd: u32) {
    if hwnd != 0 && user32::user(cpu).window(hwnd).is_some() {
        user32::window::free_window(cpu, hwnd);
    }
}

/// The text of a 32-bit METAFILEPICT block and its metafile, as the
/// presentation that OLECLI32 keeps: mapping mode, extents and bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    pub mode: u32,
    pub width: i32,
    pub height: i32,
    pub bits: Vec<u8>,
}

crate::state_fields!(Picture {
    mode,
    width,
    height,
    bits
});

impl Picture {
    /// The picture of the METAFILEPICT block `handle` of the running
    /// process.
    pub fn of(cpu: &mut Cpu, handle: u32) -> Option<Picture> {
        let header = block_bytes(cpu, handle)?;
        if header.len() < 16 {
            return None;
        }
        let word = |i: usize| u32::from_le_bytes(header[i..i + 4].try_into().unwrap());
        let bits = crate::win32::gdi32::metafile::metafile(cpu, word(12))?;
        Some(Picture {
            mode: word(0),
            width: word(4) as i32,
            height: word(8) as i32,
            bits,
        })
    }

    /// A METAFILEPICT block of the running process with a metafile of its
    /// own: its handle, or 0.
    pub fn block(&self, cpu: &mut Cpu) -> u32 {
        let metafile = crate::win32::gdi32::metafile::new_metafile(cpu, self.bits.clone());
        if metafile == 0 {
            return 0;
        }
        let mut bytes = Vec::with_capacity(16);
        bytes.extend(self.mode.to_le_bytes());
        bytes.extend(self.width.to_le_bytes());
        bytes.extend(self.height.to_le_bytes());
        bytes.extend(metafile.to_le_bytes());
        block_of(cpu, &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_parse_as_olecli32_writes_them() {
        let text = "[StdNewDocument(\"OlePrbOne\",\"OlePrbClient%CLIENT.DOC%object1#001\")]";
        let got = parse_commands(text).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].name, "StdNewDocument");
        assert_eq!(
            got[0].args,
            ["OlePrbOne", "OlePrbClient%CLIENT.DOC%object1#001"]
        );
        let got = parse_commands("[StdDoVerbItem(\"\",0,TRUE,FALSE)][StdCloseDocument]").unwrap();
        assert_eq!(got[0].args, ["", "0", "TRUE", "FALSE"]);
        assert_eq!(got[1].name, "StdCloseDocument");
        assert!(got[1].args.is_empty());
        assert!(parse_commands("StdExit").is_none());
        assert!(parse_commands("[StdShowItem(\"\"").is_none());
    }

    #[test]
    fn commands_are_written_as_windows_98_writes_them() {
        assert_eq!(
            command(
                "StdDoVerbItem",
                &[
                    Arg::Text(""),
                    Arg::Number(0),
                    Arg::Bool(true),
                    Arg::Bool(false)
                ]
            ),
            "[StdDoVerbItem(\"\",0,TRUE,FALSE)]"
        );
        assert_eq!(command("StdCloseDocument", &[]), "[StdCloseDocument]");
    }

    #[test]
    fn advise_items_split_into_item_and_event() {
        assert_eq!(split_item("/Save"), ("", Event::Save));
        assert_eq!(split_item("/Close"), ("", Event::Close));
        assert_eq!(split_item("item1"), ("item1", Event::Change));
        assert_eq!(split_item("item1/Change"), ("item1", Event::Change));
        // Letters above 7Fh, as `dosstr::from_bytes` makes them, where the
        // suffix's first byte would fall inside one.
        let item = crate::dosstr::from_bytes(b"\xE91234");
        assert_eq!(split_item(&item), (item.as_str(), Event::Change));
        let item = crate::dosstr::from_bytes(b"\xE9/Save");
        assert_eq!(split_item(&item), ("\u{E9}", Event::Save));
    }
}
