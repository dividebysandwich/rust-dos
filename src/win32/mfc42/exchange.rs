//! The dialog data exchange of numbers and strings, with its checks, and
//! CRichEditCtrl over RICHED32. See fixtures/probe-mfc42-exchange for the
//! Windows 98 SE observations.

use super::super::set_last_error;
use super::*;

/// The task kinds: DDX_Text, a refused value or CDataExchange::Fail, one
/// message, and CRichEditCtrl::Create.
pub(super) const DDX: u32 = 78;
pub(super) const REFUSE: u32 = 79;
pub(super) const MESSAGE: u32 = 80;
pub(super) const RICH: u32 = 81;

/// The step of an EXCHANGE task whose DoDataExchange was left.
pub(super) const FAILED: u16 = 3;

// CDataExchange: whether it saves into the variables, the dialog, the last
// control that was asked for, and whether that is an edit control.
const DIALOG: u32 = 4;
const LAST: u32 = 8;
const LAST_IS_EDIT: u32 = 12;

const EM_SETSEL: u32 = 0xb1;
const EM_LIMITTEXT: u32 = 0xc5;
const EM_EXSETSEL: u32 = 0x437;
const EM_SETCHARFORMAT: u32 = 0x444;
const EM_SETPARAFORMAT: u32 = 0x447;
const SCF_SELECTION: u32 = 1;
const CHARFORMAT_SIZE: u32 = 60;
const PARAFORMAT_SIZE: u32 = 156;

/// The strings that MFC looks for, first in the program, and that it also
/// gives the message box as its help context.
const PARSE_INT: u32 = 0xf110;
const INT_RANGE: u32 = 0xf112;
const STRING_SIZE: u32 = 0xf114;
const MB_ICONEXCLAMATION: u32 = 0x30;

/// DDX_Text's room for a number, and after it for the control's text, which
/// is compared with the new one if that is shorter.
const NUMBER_ROOM: u32 = 32;
const OLD_ROOM: u32 = 256;

// DDX_Text's variables after the CDataExchange.
const ID: usize = 2;
const VALUE: usize = 3;
const IS_TEXT: usize = 4;
const ITEM: usize = 5;
const NEW: usize = 6;

pub(super) fn text_int(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let vars = vec![DDX, args[0], args[1], args[2], 0];
    task::start(cpu, task::MFC42, vars, NUMBER_ROOM + OLD_ROOM)
}
pub(super) fn text_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let vars = vec![DDX, args[0], args[1], args[2], 1];
    task::start(cpu, task::MFC42, vars, NUMBER_ROOM + OLD_ROOM)
}

/// Fail gives the focus to the control prepared last.
pub(super) fn prepare(cpu: &mut Cpu, dx: u32, item: u32, edit: bool) {
    put(cpu, dx.wrapping_add(LAST), item);
    put(cpu, dx.wrapping_add(LAST_IS_EDIT), edit.into());
}

pub(super) fn text_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let dx = t.var(1);
    let item = t.var(ITEM);
    let room = t.scratch;
    match t.step {
        0 => {
            let dialog = get(cpu, dx.wrapping_add(DIALOG));
            let window = hwnd(cpu, dialog);
            let item = user32::dialog::get_dlg_item(cpu, &[window, t.var(ID)]).unwrap_or(0);
            if item == 0 {
                return refuse(cpu, t, &[0, MB_ICONEXCLAMATION, 0, 0]);
            }
            prepare(cpu, dx, item, true);
            t.set(ITEM, item);
            let is_text = t.var(IS_TEXT) != 0;
            if get(cpu, dx) != 0 {
                return if is_text {
                    let target = user32::address_of(cpu, "GetWindowTextLengthA");
                    Next::call(target, &[item], 2)
                } else {
                    get_text(cpu, item, room, NUMBER_ROOM, 1)
                };
            }
            let at = get(cpu, t.var(VALUE));
            let (new, length) = if is_text {
                (at, get(cpu, at.wrapping_sub(8)))
            } else {
                let digits = (at as i32).to_string();
                cpu.bus.guest_write_bytes(room, digits.as_bytes());
                (room, digits.len() as u32)
            };
            t.set(NEW, new);
            if length < OLD_ROOM {
                get_text(cpu, item, room + NUMBER_ROOM, OLD_ROOM, 4)
            } else {
                set_text(cpu, item, new)
            }
        }
        1 => {
            let Some(text) = msvcrt::cstr_n(cpu, room, NUMBER_ROOM as usize) else {
                return Next::Stop;
            };
            match number(&text) {
                Some(n) => {
                    put(cpu, t.var(VALUE), n as u32);
                    Next::Done(0)
                }
                None => refuse(cpu, t, &[PARSE_INT, 0, 0, 0]),
            }
        }
        2 => {
            let size = value.saturating_add(1);
            let Some(block) = msvcrt::heap_alloc(cpu, size) else {
                return Next::Done(0);
            };
            cpu.bus.guest_write_8(block, 0);
            t.set(NEW, block);
            get_text(cpu, item, block, size, 3)
        }
        3 => {
            let block = t.var(NEW);
            if let Some(text) = msvcrt::cstr_n(cpu, block, value as usize) {
                assign(cpu, t.var(VALUE), &text);
            }
            msvcrt::heap_free(cpu, block);
            Next::Done(0)
        }
        // A control that has the text already isn't told to change it.
        4 => {
            let new = msvcrt::cstr_n(cpu, t.var(NEW), OLD_ROOM as usize);
            let old = msvcrt::cstr_n(cpu, room + NUMBER_ROOM, OLD_ROOM as usize);
            if new == old {
                Next::Done(0)
            } else {
                set_text(cpu, item, t.var(NEW))
            }
        }
        _ => Next::Done(0),
    }
}

fn get_text(cpu: &mut Cpu, item: u32, at: u32, size: u32, step: u16) -> Next {
    let target = user32::address_of(cpu, "GetWindowTextA");
    Next::call(target, &[item, at, size], step)
}
fn set_text(cpu: &mut Cpu, item: u32, text: u32) -> Next {
    let target = user32::address_of(cpu, "SetWindowTextA");
    Next::call(target, &[item, text], 5)
}

/// The number that a control's text holds. A larger one becomes the largest
/// int, as strtol does, and a zero counts only when the text starts with it,
/// so "-0" is refused. Line ends may come before the number, not after it.
fn number(text: &[u8]) -> Option<i32> {
    let blank = |c: &u8| matches!(c, b' ' | b'\t');
    let start = text.iter().position(|c| !blank(c))?;
    let first = text[start];
    let start = text.iter().position(|c| !matches!(c, b' ' | 9..=13))?;
    let sign = text[start];
    let digits = &text[start + usize::from(matches!(sign, b'+' | b'-'))..];
    let count = digits.iter().take_while(|c| c.is_ascii_digit()).count();
    if count == 0 || !digits[count..].iter().all(blank) {
        return None;
    }
    let size = digits[..count]
        .iter()
        .fold(0i64, |n, c| (n * 10 + i64::from(c - b'0')).min(1 << 31));
    if size == 0 && first != b'0' {
        return None;
    }
    let n = if sign == b'-' { -size } else { size };
    Some(n.clamp(i32::MIN.into(), i32::MAX.into()) as i32)
}

// DDV_MaxChars(dx, string, count). It also limits what can be typed, unless
// it refuses the string.
pub(super) fn max_chars(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[dx, string, count] = args else {
        return Some(0);
    };
    if get(cpu, dx) != 0 {
        let text = get(cpu, string);
        let length = get(cpu, text.wrapping_sub(8));
        if length as i32 > count as i32 {
            let vars = vec![REFUSE, dx, STRING_SIZE, MB_ICONEXCLAMATION, count, 0];
            return task::start(cpu, task::MFC42, vars, 0);
        }
    }
    let last = get(cpu, dx.wrapping_add(LAST));
    if last == 0 || get(cpu, dx.wrapping_add(LAST_IS_EDIT)) == 0 {
        return Some(0);
    }
    message(cpu, last, EM_LIMITTEXT, count, 0)
}

// DDV_MinMaxInt(dx, value, low, high).
pub(super) fn min_max_int(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[dx, value, low, high] = args else {
        return Some(0);
    };
    let wanted = low as i32..=high as i32;
    if get(cpu, dx) == 0 || wanted.contains(&(value as i32)) {
        return Some(0);
    }
    let vars = vec![REFUSE, dx, INT_RANGE, MB_ICONEXCLAMATION, low, high];
    task::start(cpu, task::MFC42, vars, 0)
}

// CDataExchange::Fail.
pub(super) fn fail(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let vars = vec![REFUSE, cpu.ecx(), 0, 0, 0, 0];
    task::start(cpu, task::MFC42, vars, 0)
}

/// DDX_Control for a control that the dialog doesn't have. Where the
/// exception can't be thrown, nothing says that it is missing.
pub(super) fn no_control(cpu: &mut Cpu, dx: u32) -> Option<u32> {
    if exchange_task(cpu, dx).is_none() {
        return Some(0);
    }
    let vars = vec![REFUSE, dx, 0, MB_ICONEXCLAMATION, 0, 0];
    task::start(cpu, task::MFC42, vars, 0)
}

/// Goes on as a refusal: the string's ID, the box's type and the two
/// numbers of the text.
fn refuse(cpu: &mut Cpu, t: &mut Task, words: &[u32; 4]) -> Next {
    t.vars.truncate(2);
    t.vars.extend_from_slice(words);
    t.set(0, REFUSE);
    t.step = 0;
    refuse_step(cpu, t)
}

const STRING: usize = 2;
const KIND: usize = 3;
const FIRST: usize = 4;
const BLOCK: usize = 6;

/// A box says what is wrong with the value, its control gets the focus with
/// all its text selected, and UpdateData returns FALSE. For a control that
/// isn't there, only the box shows. Fail starts without one.
pub(super) fn refuse_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let dx = t.var(1);
    let last = get(cpu, dx.wrapping_add(LAST));
    match t.step {
        0 if t.var(KIND) | t.var(STRING) != 0 => {
            let id = t.var(STRING);
            let Some(mut text) = box_text(cpu, id, [t.var(FIRST), t.var(FIRST + 1)]) else {
                return Next::Stop;
            };
            text.push(0);
            let Some(block) = msvcrt::heap_alloc(cpu, text.len() as u32) else {
                return unwind(cpu, dx);
            };
            cpu.bus.guest_write_bytes(block, &text);
            t.set(BLOCK, block);
            exceptions::app_box(cpu, &[block, t.var(KIND), id], 1)
        }
        0 | 1 => {
            if t.step == 1 {
                // The box leaves none. Fail alone keeps the program's
                // (fixtures/probe-mfc42-commands).
                set_last_error(cpu, 0);
            }
            let block = t.var(BLOCK);
            if block != 0 {
                msvcrt::heap_free(cpu, block);
            }
            let unsupported = t.step == 1 && t.var(STRING) == 0;
            if unsupported || last == 0 || get(cpu, dx) == 0 {
                return unwind(cpu, dx);
            }
            Next::call(user32::address_of(cpu, "SetFocus"), &[last], 2)
        }
        2 if get(cpu, dx.wrapping_add(LAST_IS_EDIT)) != 0 => {
            let target = user32::address_of(cpu, "SendMessageA");
            Next::call(target, &[last, EM_SETSEL, 0, u32::MAX], 3)
        }
        _ => unwind(cpu, dx),
    }
}

/// The program's own string, or ours, with the numbers put in.
fn box_text(cpu: &mut Cpu, id: u32, numbers: [u32; 2]) -> Option<Vec<u8>> {
    let mut text = if id == 0 {
        Vec::new()
    } else {
        resource_text(cpu, id)?
    };
    if text.is_empty() {
        let ours: &[u8] = match id {
            PARSE_INT => b"Only a whole number can go here.",
            INT_RANGE => b"The number has to be in the range %1 to %2.",
            STRING_SIZE => b"The text is too long: it can have %1 characters.",
            _ => b"The program asked for a control that this window doesn't have.",
        };
        text = ours.to_vec();
    }
    if id != INT_RANGE && id != STRING_SIZE {
        return Some(text);
    }
    let mut out = Vec::new();
    let mut rest = text.as_slice();
    while let Some((&c, after)) = rest.split_first() {
        let part = match after.first() {
            Some(b'1') if c == b'%' => Some(numbers[0]),
            Some(b'2') if c == b'%' => Some(numbers[1]),
            _ => None,
        };
        if let Some(n) = part {
            out.extend((n as i32).to_string().bytes());
            rest = &after[1..];
        } else {
            out.push(c);
            rest = after;
        }
    }
    Some(out)
}

/// The exchange whose DoDataExchange called us with `dx`, if that function
/// has set no exception handler of its own.
fn exchange_task(cpu: &mut Cpu, dx: u32) -> Option<Task> {
    let t = task::callback_task(cpu, task::MFC42)?;
    let tib = process(cpu).current_thread()?.tib;
    let direct = t.var(0) == EXCHANGE && t.step == 1 && t.scratch == dx;
    (direct && get(cpu, tib) == t.var(7)).then_some(t)
}

/// UpdateData catches the exception before OnOK can EndDialog.
/// The direct callback has no guest frame to unwind in this case.
/// Do not skip a guest exception handler or another system callback.
fn unwind(cpu: &mut Cpu, dx: u32) -> Next {
    if let Some(mut t) = exchange_task(cpu, dx) {
        cpu.set_ebx(t.var(3));
        cpu.set_esi(t.var(4));
        cpu.set_edi(t.var(5));
        cpu.set_ebp(t.var(6));
        call::unwound_to(cpu, t.resume.1);
        // Where the stack was when DoDataExchange was called.
        cpu.set_esp(t.scratch);
        t.step = FAILED;
        task::go_on(cpu, t, 0);
    } else {
        super::super::fatal(cpu, "MFC42 validation with a guest exception handler", None);
    }
    Next::Stop
}

fn message(cpu: &mut Cpu, window: u32, msg: u32, wp: u32, lp: u32) -> Option<u32> {
    task::start(cpu, task::MFC42, vec![MESSAGE, window, msg, wp, lp], 0)
}
pub(super) fn message_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.step != 0 {
        return Next::Done(value);
    }
    Next::call(user32::address_of(cpu, "SendMessageA"), &t.vars[1..5], 1)
}

// CRichEditCtrl::Create(style, rectangle, parent, ID) loads the control's
// DLL first.
pub(super) fn rich_create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let vars = vec![RICH, cpu.ecx(), args[0], args[1], args[2], args[3]];
    task::start(cpu, task::MFC42, vars, 12)
}
pub(super) fn rich_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.step {
        0 => Next::Load {
            name: "RICHED32.DLL".into(),
            flags: 0,
            step: 1,
        },
        1 if value == 0 => Next::Done(0),
        1 => {
            cpu.bus.guest_write_bytes(t.scratch, b"RICHEDIT\0");
            let create = address(cpu, "CWnd_Create");
            cpu.set_ecx(t.var(1));
            let (style, rect, parent, id) = (t.var(2), t.var(3), t.var(4), t.var(5));
            Next::call(create, &[t.scratch, 0, style, rect, parent, id, 0], 2)
        }
        _ => Next::Done(value),
    }
}

pub(super) fn rich_dtor(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    lists::ensure(cpu);
    let table = window_table(cpu);
    lists::drop_window(cpu, table)
}

pub(super) fn rich_select(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    lists::send(cpu, EM_EXSETSEL, 0, args)
}

// Both formats get their size from here, whatever the program left in it.
pub(super) fn rich_char_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put(cpu, args[0], CHARFORMAT_SIZE);
    let window = hwnd(cpu, cpu.ecx());
    message(cpu, window, EM_SETCHARFORMAT, SCF_SELECTION, args[0])
}
pub(super) fn rich_para_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put(cpu, args[0], PARAFORMAT_SIZE);
    let window = hwnd(cpu, cpu.ecx());
    message(cpu, window, EM_SETPARAFORMAT, 0, args[0])
}
