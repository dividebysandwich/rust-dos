//! COMMDLG's old-style file dialog for a Windows 3.1 program, with and
//! without the `Shim::Win31FileDialog` shim (the `windows_shims=win31`
//! setting). A change of drive leaves only the file's name, so The
//! Vampire's Coffin's save, offered with its folder on the CD, goes to
//! the drive picked (#3782). Windows 98 shows the program's file name
//! as it is, Windows for Workgroups 3.11 in lower case
//! (fixtures/probe-old-file-dialog).
//!
//! The program offers a file in C:\SUB, and a timer callback picks the
//! drive (CBN_SELCHANGE) and presses OK, presses OK alone, or reads the
//! File name box. The program ends with the fourth letter of the path it
//! got back, or of the box's text: S for C:\SUB, O for C:\OTHER, in the
//! case it has; ! if GetSaveFileName gave 0. A 16-bit program gets the
//! path in upper case on both Windows.
//!
//! COMMDLG's Font dialog is here too (`font_program`).

use crate::win16;
use rust_dos::disk::MountOptions;
use rust_dos::win32::shims;
use std::fs;
use win16::{CODE, Code, program, run_with};

const SET_TIMER: u16 = 10;
const KILL_TIMER: u16 = 12;
const GET_ACTIVE_WINDOW: u16 = 60;
const GET_DLG_ITEM: u16 = 91;
const GET_DLG_ITEM_TEXT: u16 = 93;
const SET_FOCUS: u16 = 22;
const IS_WINDOW_VISIBLE: u16 = 49;
const POST_MESSAGE: u16 = 110;
const SEND_MESSAGE: u16 = 111;
const GET_SAVE_FILE_NAME: u16 = 2;

const WM_COMMAND: u16 = 0x0111;
const CBN_SELCHANGE: u16 = 1;
const CMB2: u16 = 0x0471;
const EDT1: u16 = 0x0480;
const STC1: u16 = 0x0440;
const LST2: u16 = 0x0461;
const LB_SETCURSEL: u16 = 0x0407;
const CB_SETCURSEL: u16 = 0x040E;
const LBN_SELCHANGE: u16 = 1;
const IDOK: u16 = 1;
const IDCANCEL: u16 = 2;

/// What the program's timer callback does in the dialog.
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    /// Pick the drive shown (CBN_SELCHANGE), press OK, and end the
    /// program with the path's fifth letter.
    Drive,
    /// Open the dialog in D:\ instead, pick c:, the drive box's first
    /// (CB_SETCURSEL, CBN_SELCHANGE), press OK, and end the program with
    /// the path's drive letter.
    DriveFromD,
    /// Press OK.
    Ok,
    /// End the program with the File name box's fourth letter.
    Name,
    /// Put the focus on the folder list, select its folder `.0` (with
    /// LBN_SELCHANGE when `.1`) and send OK, as Enter there does; then end
    /// the program with E if that ended the dialog, or with the length
    /// of the folder shown as a digit if it is still there: 3 for c:\, 6
    /// for c:\sub.
    Enter(u16, bool),
    /// Press Cancel; the program ends with the fourth letter of its
    /// buffer, whatever GetSaveFileName gave.
    Cancel,
    /// Select the folder list's first folder (LBN_SELCHANGE), then end
    /// the program with the File name box's first letter.
    Select,
}

/// The file the program offers, a path in another folder.
const OFFERED: &[u8] = b"C:\\OTHER\\Save1.VC\0";

/// The program: GetSaveFileName of `file` in C:\SUB, with its timer
/// callback doing `pick`.
fn save_program(file: &[u8], pick: Pick) -> Code {
    let mut code = Code::new();
    // An OPENFILENAME of Windows 3.1 (72 bytes) at BP, zeroed, and the
    // file's buffer (128 bytes) at BP+100h.
    code.emit(&[0x81, 0xEC, 0x00, 0x02]) // sub sp,200h
        .emit(&[0x89, 0xE5]) // mov bp,sp
        .emit(&[0x16, 0x07]) // push ss; pop es
        .emit(&[0x89, 0xEF]) // mov di,bp
        .emit(&[0xB9, 0x24, 0x00]) // mov cx,36
        .emit(&[0x31, 0xC0, 0xFC, 0xF3, 0xAB]); // xor ax,ax; cld; rep stosw
    // The file's name into its buffer, from this segment.
    code.emit(&[0x1E, 0x0E, 0x1F]); // push ds; push cs; pop ds
    let file_at = code.here() + 1;
    code.emit(&[0xBE, 0, 0]) // mov si,file
        .emit(&[0x8D, 0xBE, 0x00, 0x01]) // lea di,[bp+100h]
        .emit(&[0xB9, file.len() as u8, 0x00]) // mov cx,len
        .emit(&[0xF3, 0xA4, 0x1F]); // rep movsb; pop ds
    code.emit(&[0xC7, 0x46, 0x00, 72, 0]) // lStructSize
        .emit(&[0x8D, 0x86, 0x00, 0x01]) // lea ax,[bp+100h]
        .emit(&[0x89, 0x46, 0x18]) // lpstrFile
        .emit(&[0x8C, 0x56, 0x1A])
        .emit(&[0xC7, 0x46, 0x1C, 0x80, 0x00]); // nMaxFile
    let dir_at = code.here() + 3;
    code.emit(&[0xC7, 0x46, 0x28, 0, 0]) // lpstrInitialDir
        .emit(&[0x8C, 0x4E, 0x2A]);
    // SetTimer(NULL, 0, 100, callback), then GetSaveFileName.
    code.push(0).push(0).push(100);
    let callback_at = code.here() + 2;
    code.push_far(0).call("USER", SET_TIMER);
    code.emit(&[0x16, 0x55]) // push ss; push bp
        .call("COMMDLG", GET_SAVE_FILE_NAME);
    if pick != Pick::Cancel {
        code.emit(&[0x85, 0xC0, 0x75, 0x04]) // test ax,ax; jnz to the letter
            .emit(&[0xB0, b'!', 0xEB, 0x04]); // mov al,'!'; jmp to the end
    }
    let letter = match pick {
        Pick::DriveFromD => 0x00,
        Pick::Drive => 0x04,
        _ => 0x03,
    };
    code.emit(&[0x8A, 0x86, letter, 0x01]) // mov al,[bp+100h+letter]
        .exit_al();
    // The callback (hwnd, msg, id, time): KillTimer(NULL, id), then to
    // the active window, the dialog, what `pick` says.
    let callback = code.here();
    code.emit(&[0x55, 0x89, 0xE5, 0x56]) // push bp; mov bp,sp; push si
        .push(0)
        .emit(&[0xFF, 0x76, 0x0A]) // push word [bp+10]: id
        .call("USER", KILL_TIMER)
        .call("USER", GET_ACTIVE_WINDOW)
        .emit(&[0x89, 0xC6]); // mov si,ax
    if pick == Pick::Select {
        code.emit(&[0x56])
            .push(LST2)
            .call("USER", GET_DLG_ITEM)
            .emit(&[0x89, 0xC7]) // mov di,ax
            .emit(&[0x57])
            .push(LB_SETCURSEL)
            .push(0)
            .push(0)
            .push(0)
            .call("USER", SEND_MESSAGE);
        code.emit(&[0x56])
            .push(WM_COMMAND)
            .push(LST2)
            .push(LBN_SELCHANGE)
            .emit(&[0x57])
            .call("USER", SEND_MESSAGE);
        // GetDlgItemText(dialog, EDT1, ss:sp, 64) into 64 bytes of stack.
        code.emit(&[0x83, 0xEC, 0x40]) // sub sp,64
            .emit(&[0x89, 0xE7]) // mov di,sp
            .emit(&[0x56])
            .push(EDT1)
            .emit(&[0x16, 0x57]) // push ss; push di
            .push(64)
            .call("USER", GET_DLG_ITEM_TEXT)
            .emit(&[0x36, 0x8A, 0x05]) // mov al,ss:[di]
            .exit_al();
    }
    if pick == Pick::Name {
        // GetDlgItemText(dialog, EDT1, ss:sp, 64) into 64 bytes of stack.
        code.emit(&[0x83, 0xEC, 0x40]) // sub sp,64
            .emit(&[0x89, 0xE7]) // mov di,sp
            .emit(&[0x56])
            .push(EDT1)
            .emit(&[0x16, 0x57]) // push ss; push di
            .push(64)
            .call("USER", GET_DLG_ITEM_TEXT)
            .emit(&[0x36, 0x8A, 0x45, 0x03]) // mov al,ss:[di+3]
            .exit_al();
    }
    if let Pick::Enter(index, notify) = pick {
        // The folder list at DI: SetFocus, then LB_SETCURSEL.
        code.emit(&[0x56])
            .push(LST2)
            .call("USER", GET_DLG_ITEM)
            .emit(&[0x89, 0xC7]) // mov di,ax
            .emit(&[0x57])
            .call("USER", SET_FOCUS);
        code.emit(&[0x57])
            .push(LB_SETCURSEL)
            .push(index)
            .push(0)
            .push(0)
            .call("USER", SEND_MESSAGE);
        if notify {
            code.emit(&[0x56])
                .push(WM_COMMAND)
                .push(LST2)
                .push(LBN_SELCHANGE)
                .emit(&[0x57])
                .call("USER", SEND_MESSAGE);
        }
        code.emit(&[0x56])
            .push(WM_COMMAND)
            .push(IDOK)
            .push(0)
            .push(0)
            .call("USER", SEND_MESSAGE);
        // The folder shown (STC1)'s length, as a digit, if the dialog is
        // still there; E if it ended.
        code.emit(&[0x83, 0xEC, 0x40]) // sub sp,64
            .emit(&[0x89, 0xE7]) // mov di,sp
            .emit(&[0x56])
            .push(STC1)
            .emit(&[0x16, 0x57]) // push ss; push di
            .push(64)
            .call("USER", GET_DLG_ITEM_TEXT)
            .emit(&[0x04, b'0', 0x50]) // add al,'0'; push ax
            .emit(&[0x56])
            .call("USER", IS_WINDOW_VISIBLE)
            .emit(&[0x5B, 0x85, 0xC0]) // pop bx; test ax,ax
            .emit(&[0xB0, b'E', 0x74, 0x02]) // mov al,'E'; jz to the end
            .emit(&[0x88, 0xD8]) // mov al,bl
            .exit_al();
    }
    if pick == Pick::DriveFromD {
        code.emit(&[0x56]).push(CMB2).call("USER", GET_DLG_ITEM);
        code.emit(&[0x50]) // push ax: the drive box
            .push(CB_SETCURSEL)
            .push(0)
            .push(0)
            .push(0)
            .call("USER", SEND_MESSAGE);
    }
    if matches!(pick, Pick::Drive | Pick::DriveFromD) {
        code.emit(&[0x56]).push(CMB2).call("USER", GET_DLG_ITEM);
        code.emit(&[0x56])
            .push(WM_COMMAND)
            .push(CMB2)
            .push(CBN_SELCHANGE)
            .emit(&[0x50]) // push ax: the drive box
            .call("USER", SEND_MESSAGE);
    }
    let button = if pick == Pick::Cancel { IDCANCEL } else { IDOK };
    code.emit(&[0x56])
        .push(WM_COMMAND)
        .push(button)
        .push(0)
        .push(0)
        .call("USER", POST_MESSAGE)
        .emit(&[0x5E, 0x5D]) // pop si; pop bp
        .emit(&[0xCA, 0x0A, 0x00]); // retf 10
    let dir = code.here();
    code.emit(if pick == Pick::DriveFromD {
        b"D:\\\0" as &[u8]
    } else {
        b"C:\\SUB\0"
    });
    let file_text = code.here();
    code.emit(file);
    code.patch(file_at, file_text);
    code.patch(dir_at, dir);
    code.patch(callback_at, callback);
    code
}

/// The folders the program saves in, and D:, an empty folder.
fn folders(cpu: &mut rust_dos::cpu::Cpu, base: &std::path::Path) {
    fs::create_dir_all(base.join("SUB")).unwrap();
    fs::create_dir_all(base.join("OTHER")).unwrap();
    let d = base.join("d");
    fs::create_dir_all(&d).unwrap();
    cpu.bus
        .mount_drive(3, &d, MountOptions::default(), false)
        .unwrap();
}

/// Run the program offering `file` as T.EXE, with Windows 3.1's shims
/// when `win31`.
fn run_t(test: &str, file: &[u8], pick: Pick, win31: bool) -> (u8, String) {
    run_with(
        test,
        program(&save_program(file, pick), CODE),
        |cpu, base| {
            if win31 {
                cpu.bus.win32.shims = shims::win31::WIN31;
            }
            folders(cpu, base);
        },
    )
}

/// Drive c: picked in C:\SUB: the dialog shows C:'s current folder, as
/// a 16-bit program's does on Windows for Workgroups 3.11 and Windows 98,
/// and OK saves the name alone there: C:\SUB\SAVE1.VC, whose fifth
/// letter is U (A in C:\SAVE1.VC, the root).
#[test]
fn a_change_of_drive_leaves_only_the_name() {
    for win31 in [false, true] {
        let test = format!("file_dialog_drive{}", win31 as u8);
        let (letter, log) = run_t(&test, OFFERED, Pick::Drive, win31);
        assert_eq!(letter, b'U', "{win31}: {}\n{log}", letter as char);
    }
}

/// The Vampire's Coffin's case: the dialog in a folder of the CD, the
/// file offered with a path, drive c: picked, OK. The file goes to C:.
#[test]
fn a_change_from_another_drive_saves_on_the_drive_picked() {
    for win31 in [false, true] {
        let test = format!("file_dialog_from_d{}", win31 as u8);
        let (letter, log) = run_t(&test, b"D:\\Save1.VC\0", Pick::DriveFromD, win31);
        assert_eq!(letter, b'C', "{win31}: {}\n{log}", letter as char);
    }
}

#[test]
fn the_name_is_shown_in_lower_case_only_with_windows_3_1_s_dialog() {
    let (letter, log) = run_t("file_dialog_case", OFFERED, Pick::Name, false);
    assert_eq!(letter, b'O', "{}\n{log}", letter as char);
    let (letter, log) = run_t("file_dialog_case_win31", OFFERED, Pick::Name, true);
    assert_eq!(letter, b'o', "{}\n{log}", letter as char);
}

#[test]
fn a_win16_program_gets_its_file_in_upper_case() {
    let lower = b"c:\\other\\save1.vc\0";
    for win31 in [false, true] {
        let test = format!("file_dialog_t_upper{}", win31 as u8);
        let (letter, log) = run_t(&test, lower, Pick::Ok, win31);
        assert_eq!(letter, b'O', "{win31}: {}\n{log}", letter as char);
    }
}

/// OK while the folder list has the focus, as Enter there sends it, opens
/// the folder selected only if an arrow key selected it (LBN_SELCHANGE)
/// and it isn't the folder shown; it is OK otherwise, as on Windows 98
/// and Windows for Workgroups 3.11 (fixtures/probe-old-file-dialog,
/// dialogs 1, 3 and 4). In C:\SUB the list has c:\ and sub, the folder
/// shown.
#[test]
fn enter_in_the_folder_list_opens_only_another_folder_an_arrow_selected() {
    for (test, index, notify, after) in [
        ("file_dialog_enter_arrow", 0, true, b'3'),
        ("file_dialog_enter_shown", 1, true, b'E'),
        ("file_dialog_enter_quiet", 0, false, b'E'),
    ] {
        let (letter, log) = run_t(test, OFFERED, Pick::Enter(index, notify), false);
        assert_eq!(letter, after, "{test}: {}\n{log}", letter as char);
    }
}

/// After Cancel, a 16-bit program finds its file name in upper case on
/// Windows 98, and in lower case on Windows for Workgroups 3.11, which
/// lowered it as the dialog opened (fixtures/probe-old-file-dialog,
/// dialog 6).
#[test]
fn cancel_leaves_the_file_name_in_the_case_windows_gives_it() {
    let lower = b"c:\\other\\save1.vc\0";
    let (letter, log) = run_t("file_dialog_cancel", lower, Pick::Cancel, false);
    assert_eq!(letter, b'O', "{}\n{log}", letter as char);
    let (letter, log) = run_t("file_dialog_cancel_win31", OFFERED, Pick::Cancel, true);
    assert_eq!(letter, b'o', "{}\n{log}", letter as char);
}

/// A 16-bit program's pattern is shown in lower case, on Windows 98 as on
/// Windows for Workgroups 3.11, and selecting a folder leaves only the
/// pattern (fixtures/probe-old-file-dialog, dialogs 8 and 10).
#[test]
fn a_pattern_is_lower_case_and_loses_its_path() {
    let pattern = b"C:\\OTHER\\*.VC\0";
    let (letter, log) = run_t("file_dialog_pattern_case", pattern, Pick::Name, false);
    assert_eq!(letter, b'o', "{}\n{log}", letter as char);
    let (letter, log) = run_t("file_dialog_pattern_cut", pattern, Pick::Select, false);
    assert_eq!(letter, b'*', "{}\n{log}", letter as char);
    // A pattern alone, too: its fourth letter is c.
    let (letter, log) = run_t("file_dialog_bare_pattern", b"*.VC\0", Pick::Name, false);
    assert_eq!(letter, b'c', "{}\n{log}", letter as char);
}

const CHOOSE_FONT: u16 = 15;

/// A program that calls ChooseFont for Times New Roman, 19 pixels high,
/// and presses OK. It ends with the sum of iPointSize, lfOutPrecision and
/// lfHeight, a byte each, or with ! if ChooseFont gave 0. A timer presses
/// OK, or with `hooked` the program's hook as it gets WM_INITDIALOG.
fn font_program(hooked: bool) -> Code {
    // A CHOOSEFONT of Windows 3.1 (46 bytes) and its LOGFONT (50).
    let mut image = [0u8; 96];
    image[0] = 46;
    // CF_SCREENFONTS, CF_INITTOLOGFONTSTRUCT and CF_ENABLEHOOK.
    image[14] = if hooked { 0x49 } else { 0x41 };
    image[46..48].copy_from_slice(&(-19i16).to_le_bytes());
    image[54..56].copy_from_slice(&400u16.to_le_bytes());
    image[64..79].copy_from_slice(b"Times New Roman");
    let mut code = Code::new();
    // Both to BP on the stack, from this segment.
    code.emit(&[0x81, 0xEC, 0x00, 0x01]) // sub sp,100h
        .emit(&[0x89, 0xE5]) // mov bp,sp
        .emit(&[0x16, 0x07]) // push ss; pop es
        .emit(&[0x89, 0xEF]) // mov di,bp
        .emit(&[0x1E, 0x0E, 0x1F]); // push ds; push cs; pop ds
    let image_at = code.here() + 1;
    code.emit(&[0xBE, 0, 0]) // mov si,image
        .emit(&[0xB9, image.len() as u8, 0x00]) // mov cx,len
        .emit(&[0xFC, 0xF3, 0xA4, 0x1F]) // cld; rep movsb; pop ds
        .emit(&[0x8D, 0x46, 46]) // lea ax,[bp+46]
        .emit(&[0x89, 0x46, 0x08]) // lpLogFont
        .emit(&[0x8C, 0x56, 0x0A]);
    let callback_at = if hooked {
        // mov word [bp+26],callback; mov [bp+28],cs: lpfnHook
        code.emit(&[0xC7, 0x46, 26, 0, 0, 0x8C, 0x4E, 28]);
        code.here() - 5
    } else {
        code.push(0).push(0).push(100);
        let at = code.here() + 2;
        code.push_far(0).call("USER", SET_TIMER);
        at
    };
    code.emit(&[0x16, 0x55]) // push ss; push bp
        .call("COMMDLG", CHOOSE_FONT)
        .emit(&[0x85, 0xC0, 0x75, 0x04]) // test ax,ax; jnz to the sum
        .emit(&[0xB0, b'!', 0xEB, 0x09]) // mov al,'!'; jmp to the end
        .emit(&[0x8A, 0x46, 12]) // mov al,[bp+12]: iPointSize
        .emit(&[0x02, 0x46, 60]) // add al,[bp+60]: lfOutPrecision
        .emit(&[0x02, 0x46, 46]) // add al,[bp+46]: lfHeight
        .exit_al();
    // The callback: KillTimer(NULL, id), then OK to the dialog. The hook
    // skips that for another message than WM_INITDIALOG, and returns 0.
    let callback = code.here();
    code.emit(&[0x55, 0x89, 0xE5]); // push bp; mov bp,sp
    if hooked {
        // cmp word [bp+12],110h; je over the next; xor ax,ax; pop bp;
        // retf 10; push word [bp+14]: hwnd
        code.emit(&[0x81, 0x7E, 12, 0x10, 0x01, 0x74, 0x06])
            .emit(&[0x31, 0xC0, 0x5D, 0xCA, 0x0A, 0x00])
            .emit(&[0xFF, 0x76, 14]);
    } else {
        code.push(0)
            .emit(&[0xFF, 0x76, 0x0A]) // push word [bp+10]: id
            .call("USER", KILL_TIMER)
            .call("USER", GET_ACTIVE_WINDOW)
            .emit(&[0x50]); // push ax
    }
    code.push(WM_COMMAND)
        .push(IDOK)
        .push(0)
        .push(0)
        .call("USER", POST_MESSAGE)
        // xor ax,ax; pop bp; retf 10
        .emit(&[0x31, 0xC0, 0x5D, 0xCA, 0x0A, 0x00]);
    let image_here = code.here();
    code.emit(&image);
    code.patch(image_at, image_here);
    code.patch(callback_at, callback);
    code
}

/// COMMDLG's ChooseFont shows the Font dialog and gives its choice back
/// in the 16-bit structures: 14 points, OUT_STROKE_PRECIS and -19 pixels
/// (Deja Vu's and Mordor's font settings, #5048).
#[test]
fn a_win16_program_chooses_a_font() {
    let code = font_program(false);
    let (sum, log) = run_with("choose_font", program(&code, CODE), |_, _| {});
    assert_eq!(sum, 140u8.wrapping_add(3).wrapping_sub(19), "{log}");
}

/// A 16-bit program's hook gets the Font dialog's messages, WM_INITDIALOG
/// among them ("hook" in fixtures/probe-font-dialog). Only the hook closes
/// the dialog here.
#[test]
fn a_win16_programs_hook_gets_the_font_dialogs_messages() {
    let code = font_program(true);
    let (sum, log) = run_with("choose_font_hook", program(&code, CODE), |_, _| {});
    assert_eq!(sum, 140u8.wrapping_add(3).wrapping_sub(19), "{log}");
}
