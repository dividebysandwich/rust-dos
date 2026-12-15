//! Win16 Video for Windows: the built-in AVIFILE.DLL and MSVIDEO.DLL of
//! Windows 98 SE, which go on to AVIFIL32 and MSVFW32. The programs are
//! made byte by byte (tests/common/win16).

use crate::win16;
use crate::win16_mmsystem_tests::avi_clip;
use rust_dos::config::WindowsVersion;

use win16::{CODE, Code, program, run_with};

const AVI_FILE_INIT: u16 = 100;
const AVI_FILE_EXIT: u16 = 101;
const AVI_FILE_OPEN: u16 = 102;
const AVI_FILE_RELEASE: u16 = 141;
const AVI_FILE_GET_STREAM: u16 = 143;
const AVI_STREAM_RELEASE: u16 = 161;
const AVI_STREAM_INFO: u16 = 162;
const VIDEO_FOR_WINDOWS_VERSION: u16 = 2;
const IC_GET_INFO: u16 = 212;

/// Where the program keeps things in its data segment: the IAVIFile and
/// IAVIStream pointers, and the AVISTREAMINFO with a word after it.
const FILE: u16 = 0x10;
const STREAM: u16 = 0x14;
const INFO: u16 = 0x100;
/// The 16-bit AVISTREAMINFO's size: its rcFrame is a RECT of words.
const INFO_SIZE: u16 = 0x84;

fn lo(v: u16) -> u8 {
    v as u8
}

fn hi(v: u16) -> u8 {
    (v >> 8) as u8
}

/// End with `fail` unless the last comparison found them equal.
fn or_fail(code: &mut Code, fail: u8) {
    code.emit(&[0x74, 0x06]) // je over the exit
        .emit(&[0xB0, fail, 0xB4, 0x4C, 0xCD, 0x21]);
}

/// End with `fail` unless DX:AX is `value`.
fn expect_dx_ax(code: &mut Code, value: u32, fail: u8) {
    let (l, h) = (value as u16, (value >> 16) as u16);
    code.emit(&[0x3D, lo(l), hi(l)]);
    or_fail(code, fail);
    code.emit(&[0x81, 0xFA, lo(h), hi(h)]);
    or_fail(code, fail);
}

/// End with `fail` unless the word at `at` is `value`.
fn expect_word(code: &mut Code, at: u16, value: u16, fail: u8) {
    code.emit(&[0x81, 0x3E, lo(at), hi(at), lo(value), hi(value)]);
    or_fail(code, fail);
}

/// push dword [at].
fn push_dword(code: &mut Code, at: u16) {
    let high = at + 2;
    code.emit(&[0xFF, 0x36, lo(high), hi(high)])
        .emit(&[0xFF, 0x36, lo(at), hi(at)]);
}

/// A program opens an AVI file with the built-in AVIFILE, gets its video
/// stream and its AVISTREAMINFO in the 16-bit layout: 132 bytes, with
/// rcFrame as four words, and nothing written after them. MSVIDEO's
/// VideoForWindowsVersion is 98 SE's, 4.03.1998.
#[test]
fn avifile_gives_a_streams_info_in_the_16_bit_layout() {
    let (exit, log) = stream_info("vfw16_stream_info", WindowsVersion::Win98Se, 0x0403_07CE);
    assert_eq!(exit, 1, "{log}");
}

/// On the built-in Windows 95, VideoForWindowsVersion is Windows 95's,
/// 4.00.950, as its MSVIDEO.DLL in SYSTEM is.
#[test]
fn video_for_windows_version_is_windows_95s_there() {
    let (exit, log) = stream_info("vfw16_stream_info_95", WindowsVersion::Win95, 0x0400_03B6);
    assert_eq!(exit, 1, "{log}");
}

/// The program of `avifile_gives_a_streams_info_in_the_16_bit_layout`,
/// run on the built-in Windows `version`, which VideoForWindowsVersion
/// gives as `vfw`: its exit code, 1 or the number of the check that
/// failed, and the log.
fn stream_info(test: &str, version: WindowsVersion, vfw: u32) -> (u8, String) {
    let mut code = Code::new();
    code.call("AVIFILE", AVI_FILE_INIT);
    // AVIFileOpen(&file, "CLIP.AVI", OF_READ, NULL)
    code.emit(&[0x1E]).push(FILE);
    let name = code.here() + 2;
    code.push_far(0).push(0).push(0).push(0);
    code.call("AVIFILE", AVI_FILE_OPEN);
    expect_dx_ax(&mut code, 0, 2);
    // AVIFileGetStream(file, &stream, streamtypeVIDEO, 0)
    push_dword(&mut code, FILE);
    code.emit(&[0x1E]).push(STREAM);
    code.push(0x7364).push(0x6976).push(0).push(0);
    code.call("AVIFILE", AVI_FILE_GET_STREAM);
    expect_dx_ax(&mut code, 0, 3);
    // mov word [INFO+INFO_SIZE],0BEEFh
    let after = INFO + INFO_SIZE;
    code.emit(&[0xC7, 0x06, lo(after), hi(after), 0xEF, 0xBE]);
    // AVIStreamInfo(stream, &info, sizeof info)
    push_dword(&mut code, STREAM);
    code.emit(&[0x1E]).push(INFO).push(0).push(INFO_SIZE);
    code.call("AVIFILE", AVI_STREAM_INFO);
    expect_dx_ax(&mut code, 0, 4);
    expect_word(&mut code, INFO, 0x6976, 5); // fccType "vids"
    expect_word(&mut code, INFO + 2, 0x7364, 6);
    expect_word(&mut code, INFO + 32, 12, 7); // dwLength
    expect_word(&mut code, INFO + 56, 32, 8); // rcFrame.right
    expect_word(&mut code, INFO + 58, 32, 9); // rcFrame.bottom
    expect_word(&mut code, INFO + 60, 0, 10); // dwEditCount
    expect_word(&mut code, after, 0xBEEF, 11);
    push_dword(&mut code, STREAM);
    code.call("AVIFILE", AVI_STREAM_RELEASE);
    push_dword(&mut code, FILE);
    code.call("AVIFILE", AVI_FILE_RELEASE);
    code.call("AVIFILE", AVI_FILE_EXIT);
    code.call("MSVIDEO", VIDEO_FOR_WINDOWS_VERSION);
    expect_dx_ax(&mut code, vfw, 12);
    code.emit(&[0xB0, 0x01]).exit_al();
    let name_at = code.here();
    code.emit(b"CLIP.AVI\0");
    code.patch(name, name_at);
    run_with(test, program(&code, CODE), |cpu, dir| {
        cpu.bus.win32.version = version;
        std::fs::write(dir.join("CLIP.AVI"), avi_clip()).unwrap();
    })
}

/// ICGetInfo of a handle that isn't an open codec's gives MSVFW32's
/// ICERR_BADHANDLE (-8) and writes nothing into the 16-bit ICINFO.
#[test]
fn ic_get_info_of_a_bad_handle_is_an_error() {
    let mut code = Code::new();
    // mov word [INFO],0BEEFh
    code.emit(&[0xC7, 0x06, lo(INFO), hi(INFO), 0xEF, 0xBE]);
    // ICGetInfo(1234h, &info, 296)
    code.push(0x1234).emit(&[0x1E]).push(INFO).push(0).push(296);
    code.call("MSVIDEO", IC_GET_INFO);
    expect_dx_ax(&mut code, 0xFFFF_FFF8, 2);
    expect_word(&mut code, INFO, 0xBEEF, 3);
    code.emit(&[0xB0, 0x01]).exit_al();
    let (exit, log) = run_with("vfw16_get_info_bad", program(&code, CODE), |_, _| {});
    assert_eq!(exit, 1, "{log}");
}

/// A wildcard lookup keeps the last enumerated ICINFO even though
/// the index is out of range (fixtures/probe-win16-icinstall).
#[test]
fn failed_wildcard_lookup_leaves_the_last_codec_in_icinfo() {
    let mut code = Code::new();
    code.push(0).push(0).push(0x7A78).push(0x7071);
    code.emit(&[0x1E]).push(INFO).call("MSVIDEO", 200);
    expect_ax(&mut code, 0, 2);
    expect_word(&mut code, INFO, 296, 3);
    expect_word(&mut code, INFO + 4, 0x6976, 4); // vidc
    expect_word(&mut code, INFO + 6, 0x6364, 5);
    expect_word(&mut code, INFO + 8, 0x7669, 6); // iv50
    expect_word(&mut code, INFO + 10, 0x3035, 7);
    expect_word(&mut code, INFO + 20, 0x104, 8);
    code.emit(&[0xB0, 1]).exit_al();
    let (exit, log) = run_with("vfw16_wildcard", program(&code, CODE), |cpu, _| {
        cpu.bus.win32.version = WindowsVersion::Win98Se;
    });
    assert_eq!(exit, 1, "{log}");
}

fn expect_ax(code: &mut Code, value: u16, fail: u8) {
    code.emit(&[0x3D, lo(value), hi(value)]);
    or_fail(code, fail);
}

/// The callback in fixtures/probe-win16-icinstall gets ICM_GETINFO
/// before DRV_OPEN, then its instance ID on messages and DRV_CLOSE.
/// Removal leaves no entry, even after a second registration.
#[test]
fn installed_codec_receives_messages_until_closed_and_removed() {
    fn pair(code: &mut Code) {
        // The probe's "test" and "qpxz".
        code.push(0x7473).push(0x6574).push(0x7A78).push(0x7071);
    }

    let mut code = Code::new();
    let mut fixups = Vec::new();
    code.emit(&[0xC7, 0x06, lo(INFO), hi(INFO), 0, 0]);
    for _ in 0..2 {
        pair(&mut code);
        fixups.push(code.here() + 2);
        code.push_far(0).push(0).push(0).push(1);
        code.call("MSVIDEO", 201); // ICInstall, ICINSTALL_FUNCTION
        expect_ax(&mut code, 1, 2);
    }
    pair(&mut code);
    code.push(2).call("MSVIDEO", 203); // ICOpen, ICMODE_DECOMPRESS
    code.emit(&[0xA3, lo(FILE), hi(FILE)]); // mov [FILE],ax
    expect_word(&mut code, INFO, 2, 3);
    code.emit(&[0x50]).push(0x4001).push(0).push(0).push(0).push(0);
    code.call("MSVIDEO", 205); // ICSendMessage
    expect_dx_ax(&mut code, 0x2345_002A, 4);
    expect_word(&mut code, INFO, 3, 5);
    code.emit(&[0xFF, 0x36, lo(FILE), hi(FILE)])
        .call("MSVIDEO", 204);
    expect_word(&mut code, INFO, 4, 6);
    for (i, (msg, id)) in [(0x5002, 0), (3, 0), (0x4001, 7), (4, 7)]
        .into_iter()
        .enumerate()
    {
        let at = INFO + 2 + i as u16 * 8;
        expect_word(&mut code, at, msg, 10 + i as u8);
        expect_word(&mut code, at + 2, id, 14 + i as u8);
        let high = if id == 0 { 0 } else { 0x1234 };
        expect_word(&mut code, at + 4, high, 18 + i as u8);
    }
    pair(&mut code);
    code.push(0).call("MSVIDEO", 202); // ICRemove
    expect_ax(&mut code, 1, 8);
    pair(&mut code);
    code.push(2).call("MSVIDEO", 203);
    expect_ax(&mut code, 0, 9);
    code.emit(&[0xB0, 1]).exit_al();

    for fixup in fixups {
        code.patch(fixup, code.here());
    }
    // Pascal DriverProc(id, driver, message, first, second).
    code.emit(&[0x55, 0x89, 0xE5]); // push bp, mov bp,sp
    // Keep each message and instance ID in the order received.
    code.emit(&[0x8B, 0x1E, lo(INFO), hi(INFO)]); // mov bx,[INFO]
    code.emit(&[0xFF, 0x06, lo(INFO), hi(INFO)]); // inc word [INFO]
    code.emit(&[0xC1, 0xE3, 3]); // shl bx,3
    code.emit(&[0x8B, 0x46, 0x14, 0x89, 0x87, lo(INFO + 6), hi(INFO + 6)]);
    code.emit(&[0x8B, 0x46, 0x12, 0x89, 0x87, lo(INFO + 4), hi(INFO + 4)]); // id
    code.emit(&[0x8B, 0x46, 0x0E, 0x89, 0x87, lo(INFO + 2), hi(INFO + 2)]); // message
    code.emit(&[0x31, 0xD2]); // xor dx,dx
    for (msg, answer, high) in [(0x5002, 296, 0), (3, 7, 0x1234), (0x4001, 42, 0x2345)] {
        code.emit(&[0x3D, lo(msg), hi(msg), 0x75, 10]); // cmp ax,msg then jne
        code.emit(&[0xBA, lo(high), hi(high)]); // mov dx,high
        code.emit(&[0xB8, lo(answer), hi(answer), 0x5D, 0xCA, 16, 0]); // return
    }
    code.emit(&[0xB8, 1, 0]); // DRV_CLOSE
    code.emit(&[0x5D, 0xCA, 16, 0]); // pop bp, retf 16
    let (exit, log) = run_with("vfw16_codec", program(&code, CODE), |cpu, _| {
        cpu.bus.win32.version = WindowsVersion::Win98Se;
    });
    assert_eq!(exit, 1, "{log}");
}
