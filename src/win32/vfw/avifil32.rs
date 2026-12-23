//! AVIFIL32.DLL: AVI files and their streams. AVIFileOpenA and
//! AVIFileOpenW read a file's headers and index (avi.rs) and give an
//! IAVIFile, whose streams are IAVIStreams; the AVIFile and AVIStream
//! functions go to their methods. The interfaces' behaviour follows Wine's avifile.c
//! and api.c (LGPL 2.1 or later):
//!
//! Copyright 1999 Marcus Meissner
//! Copyright 2002-2003 Michael Günnewig
//!
//! A file's streams count as references to it, as in Wine: the file is
//! closed when the last of its interfaces is released.
//!
//! AVIFileOpenA/W with OF_CREATE makes a new file to write: its streams
//! come from AVIFileCreateStream, their formats from AVIStreamSetFormat
//! and their chunks from AVIStreamWrite, which writer.rs lays out as
//! Windows 98 SE's AVIFIL32 does. A file that was there before can be
//! opened with write access, as on Windows 98 SE, but writing its streams
//! isn't there: AVIStreamSetFormat and AVIStreamWrite end the program
//! with a message that says so. The WAVE file handler, the WriteData,
//! Delete, SetInfo and EndRecord methods, AVIStreamCreate, editing,
//! compressing, AVISave and the clipboard functions aren't there either.
//! A program that calls one of these functions that is in the table ends
//! with a message naming it.
//!
//! AVIStreamGetFrameOpen gives an IGetFrame, which decompresses a video
//! stream's frames to a DIB of its own, as Wine's getframe.c does. It
//! takes 16, 24 or 32 bits a pixel; the default is 24.

use super::avi::{self, Avi};
use super::codec::{self, Codec, dib_size};
use super::writer::{self, Entry, Writer};
use crate::cpu::Cpu;
use crate::savestate::Since;
use crate::win32::com::{self, Guid};
use crate::win32::gdi32::surface::dib_stride;
use crate::win32::kernel32;
use crate::win32::stubs::{self, Api, Conv, Dll, Vtable};

pub static DLL: Dll = Dll {
    name: "AVIFIL32.DLL",
    base: 0xBF78_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: VTABLES,
    resources: None,
};

const fn stdcall(name: &'static str, ordinal: u16, args: u8, handler: stubs::Handler) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Stdcall,
        handler,
    }
}

/// The functions, then the interfaces' methods. Append only (see
/// `stubs`).
static APIS: &[Api] = &[
    stdcall("AVIFileInit", 15, 0, nothing),
    stdcall("AVIFileExit", 10, 0, nothing),
    stdcall("AVIFileOpenA", 17, 4, avi_file_open),
    stdcall("AVIFileOpen", 16, 4, avi_file_open),
    stdcall("AVIFileAddRef", 5, 1, file_add_ref),
    stdcall("AVIFileRelease", 20, 1, file_release),
    stdcall("AVIFileGetStream", 11, 4, file_get_stream),
    stdcall("AVIFileInfoA", 13, 3, avi_file_info_a),
    stdcall("AVIFileInfo", 12, 3, avi_file_info_a),
    stdcall("AVIStreamAddRef", 35, 1, stream_add_ref),
    stdcall("AVIStreamRelease", 53, 1, stream_release),
    stdcall("AVIStreamInfoA", 44, 3, avi_stream_info_a),
    stdcall("AVIStreamInfo", 43, 3, avi_stream_info_a),
    stdcall("AVIStreamReadFormat", 52, 4, stream_read_format),
    stdcall("AVIStreamRead", 50, 7, stream_read),
    stdcall("AVIStreamStart", 56, 1, avi_stream_start),
    stdcall("AVIStreamLength", 46, 1, avi_stream_length),
    stdcall("AVIStreamBeginStreaming", 36, 4, nothing),
    stdcall("AVIStreamEndStreaming", 38, 1, nothing),
    stdcall("AVIStreamSampleToTime", 54, 2, avi_stream_sample_to_time),
    stdcall("AVIStreamTimeToSample", 57, 2, avi_stream_time_to_sample),
    stdcall("AVIStreamFindSample", 39, 3, stream_find_sample),
    stdcall("IAVIFile_QueryInterface", 0, 3, file_query_interface),
    stdcall("IAVIFile_AddRef", 0, 1, file_add_ref),
    stdcall("IAVIFile_Release", 0, 1, file_release),
    stdcall("IAVIFile_Info", 0, 3, file_info_w),
    stdcall("IAVIFile_GetStream", 0, 4, file_get_stream),
    stdcall("IAVIFile_CreateStream", 0, 3, file_create_stream_w),
    stdcall("IAVIFile_WriteData", 0, 4, read_only),
    stdcall("IAVIFile_ReadData", 0, 4, no_data),
    stdcall("IAVIFile_EndRecord", 0, 1, read_only),
    stdcall("IAVIFile_DeleteStream", 0, 3, read_only),
    stdcall("IAVIStream_QueryInterface", 0, 3, stream_query_interface),
    stdcall("IAVIStream_AddRef", 0, 1, stream_add_ref),
    stdcall("IAVIStream_Release", 0, 1, stream_release),
    stdcall("IAVIStream_Create", 0, 3, unsupported),
    stdcall("IAVIStream_Info", 0, 3, stream_info_w),
    stdcall("IAVIStream_FindSample", 0, 3, stream_find_sample),
    stdcall("IAVIStream_ReadFormat", 0, 4, stream_read_format),
    stdcall("IAVIStream_SetFormat", 0, 4, stream_set_format),
    stdcall("IAVIStream_Read", 0, 7, stream_read),
    stdcall("IAVIStream_Write", 0, 8, stream_write),
    stdcall("IAVIStream_Delete", 0, 3, read_only),
    stdcall("IAVIStream_ReadData", 0, 4, no_data),
    stdcall("IAVIStream_WriteData", 0, 4, read_only),
    stdcall("IAVIStream_SetInfo", 0, 3, read_only),
    stdcall("AVIStreamGetFrameOpen", 42, 2, avi_stream_get_frame_open),
    stdcall("AVIStreamGetFrame", 40, 2, get_frame_get),
    stdcall("AVIStreamGetFrameClose", 41, 1, get_frame_release),
    stdcall("IGetFrame_QueryInterface", 0, 3, get_frame_query_interface),
    stdcall("IGetFrame_AddRef", 0, 1, get_frame_add_ref),
    stdcall("IGetFrame_Release", 0, 1, get_frame_release),
    stdcall("IGetFrame_GetFrame", 0, 2, get_frame_get),
    stdcall("IGetFrame_Begin", 0, 4, nothing),
    stdcall("IGetFrame_End", 0, 1, nothing),
    stdcall("IGetFrame_SetFormat", 0, 7, get_frame_set_format),
    stdcall("AVIStreamOpenFromFileA", 48, 6, avi_stream_open_from_file),
    stdcall("AVIStreamOpenFromFile", 47, 6, avi_stream_open_from_file),
    stdcall("AVIFileCreateStreamA", 7, 3, avi_file_create_stream_a),
    stdcall("AVIFileCreateStream", 6, 3, avi_file_create_stream_a),
    stdcall("AVIFileCreateStreamW", 8, 3, file_create_stream_w),
    stdcall("AVIStreamSetFormat", 55, 4, stream_set_format),
    stdcall("AVIStreamWrite", 58, 8, stream_write),
    stdcall("AVIFileReadData", 19, 4, file_read_data),
    stdcall("AVIFileWriteData", 21, 4, file_write_data),
    stdcall("AVIFileEndRecord", 9, 1, file_end_record),
    stdcall("AVIStreamReadData", 51, 4, stream_read_data),
    stdcall("AVIStreamWriteData", 59, 4, stream_write_data),
    stdcall("AVIStreamCreate", 37, 4, stream_create),
    stdcall("AVIMakeFileFromStreams", 24, 3, make_file_from_streams),
    stdcall("AVIMakeCompressedStream", 23, 4, make_compressed_stream),
    stdcall("AVISaveOptions", 29, 5, save_options),
    stdcall("AVISaveOptionsFree", 30, 2, save_options_free),
    stdcall("AVISaveVA", 32, 6, save_va),
    Api {
        name: "AVISave",
        ordinal: 27,
        args: 0,
        conv: Conv::Cdecl,
        handler: save,
    },
    Api {
        name: "AVISaveA",
        ordinal: 28,
        args: 0,
        conv: Conv::Cdecl,
        handler: save_a,
    },
    stdcall("CreateEditableStream", 61, 2, create_editable_stream),
    stdcall("AVIFileOpenW", 18, 4, avi_file_open_w),
];

static VTABLES: &[Vtable] = &[
    Vtable {
        name: "IAVIFile",
        methods: &[
            "IAVIFile_QueryInterface",
            "IAVIFile_AddRef",
            "IAVIFile_Release",
            "IAVIFile_Info",
            "IAVIFile_GetStream",
            "IAVIFile_CreateStream",
            "IAVIFile_WriteData",
            "IAVIFile_ReadData",
            "IAVIFile_EndRecord",
            "IAVIFile_DeleteStream",
        ],
    },
    Vtable {
        name: "IAVIStream",
        methods: &[
            "IAVIStream_QueryInterface",
            "IAVIStream_AddRef",
            "IAVIStream_Release",
            "IAVIStream_Create",
            "IAVIStream_Info",
            "IAVIStream_FindSample",
            "IAVIStream_ReadFormat",
            "IAVIStream_SetFormat",
            "IAVIStream_Read",
            "IAVIStream_Write",
            "IAVIStream_Delete",
            "IAVIStream_ReadData",
            "IAVIStream_WriteData",
            "IAVIStream_SetInfo",
        ],
    },
    Vtable {
        name: "IGetFrame",
        methods: &[
            "IGetFrame_QueryInterface",
            "IGetFrame_AddRef",
            "IGetFrame_Release",
            "IGetFrame_GetFrame",
            "IGetFrame_Begin",
            "IGetFrame_End",
            "IGetFrame_SetFormat",
        ],
    },
];

const IAVIFILE: usize = 0;
const IAVISTREAM: usize = 1;
const IGETFRAME: usize = 2;

const fn guid_0002(d1: u32) -> Guid {
    Guid::new(d1, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46])
}
const CLSID_AVIFILE: Guid = guid_0002(0x0002_0000);
const CLSID_WAVFILE: Guid = guid_0002(0x0002_0003);
const IID_IAVIFILE: Guid = guid_0002(0x0002_0020);
const IID_IAVISTREAM: Guid = guid_0002(0x0002_0021);
const IID_IGETFRAME: Guid = guid_0002(0x0002_0023);

/// AVIERR_*: MAKE_SCODE(SEVERITY_ERROR, FACILITY_ITF, 0x4000 + n).
const fn avierr(n: u32) -> u32 {
    0x8004_4000 + n
}
const AVIERR_OK: u32 = 0;
const AVIERR_UNSUPPORTED: u32 = avierr(101);
const AVIERR_BADFORMAT: u32 = avierr(102);
const AVIERR_MEMORY: u32 = avierr(103);
const AVIERR_BADPARAM: u32 = avierr(106);
const AVIERR_BADSIZE: u32 = avierr(107);
const AVIERR_BADHANDLE: u32 = avierr(108);
const AVIERR_FILEREAD: u32 = avierr(109);
const AVIERR_FILEOPEN: u32 = avierr(111);
const AVIERR_READONLY: u32 = avierr(114);
const AVIERR_NODATA: u32 = avierr(115);
const AVIERR_BUFFERTOOSMALL: u32 = avierr(116);
const AVIERR_ERROR: u32 = avierr(199);

/// OpenFile's modes that write.
const OF_WRITE: u32 = 0x0001;
const OF_READWRITE: u32 = 0x0002;
const OF_CREATE: u32 = 0x1000;

/// AVIFILECAPS_CANREAD, and the streams' types.
const AVIFILECAPS_CANREAD: u32 = 1;
const STREAMTYPE_VIDEO: u32 = u32::from_le_bytes(*b"vids");
const STREAMTYPE_AUDIO: u32 = u32::from_le_bytes(*b"auds");

/// AVISTREAMINFOA's and AVISTREAMINFOW's sizes; their names start at 76.
const AVISTREAMINFOA: usize = 140;
const AVISTREAMINFOW: usize = 204;
/// AVIFILEINFOA's and AVIFILEINFOW's; their file types start at 44.
const AVIFILEINFOA: usize = 108;
const AVIFILEINFOW: usize = 172;

/// AVIStreamRead's AVISTREAMREAD_CONVENIENT. In a stream read by blocks,
/// it's the rest of the chunk's blocks, or those that fit (`block_read`).
/// In others, it's as many samples as fit, or one of variable size.
const AVISTREAMREAD_CONVENIENT: i32 = -1;

/// FindSample's flags: which way (backward without one of these), what
/// to find, and what to give for it.
const FIND_NEXT: u32 = 0x01;
const FIND_FROM_START: u32 = 0x08;
const FIND_TYPE: u32 = 0xF0;
const FIND_KEY: u32 = 0x10;
const FIND_ANY: u32 = 0x20;
const FIND_RET: u32 = 0xF000;
const FIND_POS: u32 = 0x0000;

/// BITMAPINFOHEADER's size, and BI_RGB.
const BITMAPINFOHEADER: usize = 40;
const BI_RGB: u32 = 0;

/// AVIStreamGetFrameOpen's AVIGETFRAMEF_BESTDISPLAYFMT, which comes as
/// the pointer to the wanted format.
const BESTDISPLAYFMT: u32 = 1;

/// An open AVI file.
#[derive(Clone, Debug, Default)]
pub struct AviFile {
    /// The file's handle, its headers and index, and its name.
    handle: u32,
    avi: Avi,
    name: String,
    /// References to it and to its streams.
    refs: u32,
    /// Its IAVIFile, and the IAVIStream of each stream once asked for.
    iface: u32,
    streams: Vec<u32>,
    /// What a file opened to write keeps; None for one opened to read.
    writer: Since<{ super::WRITER_SAVED }, Option<Writer>>,
}

crate::state_fields!(AviFile {
    handle,
    avi,
    name,
    refs,
    iface,
    streams,
    writer
});

fn dll_index() -> usize {
    stubs::find_dll(DLL.name).expect("AVIFIL32 is a built-in DLL")
}

fn files(cpu: &mut Cpu) -> &mut Vec<Option<AviFile>> {
    &mut crate::win32::process(cpu).vfw.files
}

/// The file an interface pointer is of, and the stream it is (None for
/// the file's own interface).
fn object(cpu: &mut Cpu, this: u32) -> Option<(usize, Option<usize>)> {
    let (vtable, id) = com::interface_of(cpu, dll_index(), this)?;
    if vtable == IGETFRAME {
        return None;
    }
    let slot = (id as usize).checked_sub(1)?;
    files(cpu).get(slot)?.as_ref()?;
    let stream = (vtable == IAVISTREAM).then(|| cpu.bus.guest_read_32(this + com::HEADER) as usize);
    Some((slot, stream))
}

fn file(cpu: &mut Cpu, slot: usize) -> &mut AviFile {
    files(cpu)[slot].as_mut().expect("an open AVI file")
}

fn write_32(cpu: &mut Cpu, at: u32, value: u32) {
    if at != 0 && cpu.bus.guest_probe(at, 4, true) {
        cpu.bus.guest_write_32(at, value);
    }
}

/// What needs no doing here: AVIFileInit and AVIFileExit, and streaming,
/// which the file handler has no IAVIStreaming for, so that neither
/// AVIStreamBeginStreaming nor IGetFrame::Begin prepares anything.
fn nothing(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(AVIERR_OK)
}

fn unsupported(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(AVIERR_UNSUPPORTED)
}

fn read_only(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(AVIERR_READONLY)
}

/// ReadData: a file's or stream's extra chunks, which aren't kept.
fn no_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    write_32(cpu, args[3], 0);
    Some(AVIERR_NODATA)
}

/// The AVIFile and AVIStream forms of the ReadData, WriteData and
/// EndRecord methods: the method's answer for one of this DLL's files or
/// streams, and AVIERR_BADHANDLE for anything else, as the other
/// AVIFile and AVIStream functions here give.
fn file_read_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    of_file(cpu, args, no_data)
}

fn file_write_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    of_file(cpu, args, read_only)
}

fn file_end_record(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    of_file(cpu, args, read_only)
}

fn stream_read_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    of_stream(cpu, args, no_data)
}

fn stream_write_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    of_stream(cpu, args, read_only)
}

fn of_file(cpu: &mut Cpu, args: &[u32], method: stubs::Handler) -> Option<u32> {
    match object(cpu, args[0]) {
        Some((_, None)) => method(cpu, args),
        _ => Some(AVIERR_BADHANDLE),
    }
}

fn of_stream(cpu: &mut Cpu, args: &[u32], method: stubs::Handler) -> Option<u32> {
    match stream(cpu, args[0]) {
        Some(_) => method(cpu, args),
        None => Some(AVIERR_BADHANDLE),
    }
}

// Making streams, editing, compressing and saving: programs that play
// files bind them with the rest (Age of Wonders' video package does, and
// stops when one is missing), so they are in the table. Those returning
// an HRESULT fail from guest code with E_NOTIMPL, and AVISaveOptions, a
// BOOL, with FALSE, as when the user cancels its dialog.
crate::win32::not_written_handlers! {
    DLL.name;
    stream_create: "AVIStreamCreate" => com::E_NOTIMPL,
    make_file_from_streams: "AVIMakeFileFromStreams" => com::E_NOTIMPL,
    make_compressed_stream: "AVIMakeCompressedStream" => com::E_NOTIMPL,
    save_options: "AVISaveOptions" => 0,
    save_options_free: "AVISaveOptionsFree" => com::E_NOTIMPL,
    save_va: "AVISaveVA" => com::E_NOTIMPL,
    save: "AVISave" => com::E_NOTIMPL,
    save_a: "AVISaveA" => com::E_NOTIMPL,
    create_editable_stream: "CreateEditableStream" => com::E_NOTIMPL,
}

/// An IGetFrame: a video stream's frames as DIBs.
#[derive(Clone, Debug, Default)]
pub struct GetFrame {
    /// The file and stream, of which it holds a reference, and the
    /// file's IAVIFile, which tells the file from a later one in its
    /// slot (`frame_file`).
    file: usize,
    file_iface: u32,
    stream: usize,
    iface: u32,
    refs: u32,
    /// The source's compression (BI_RGB for none) and size.
    compression: u32,
    width: u32,
    height: u32,
    /// The bits a pixel of the DIB given out, its header's bytes (with
    /// the palette of an uncompressed source), its rows' bytes and where
    /// it is.
    bits: u16,
    header: u32,
    image: u32,
    buffer: u32,
    /// The last sample decoded, or -1.
    last: i64,
    codec: Codec,
}

crate::state_fields!(GetFrame {
    file,
    file_iface,
    stream,
    iface,
    refs,
    compression,
    width,
    height,
    bits,
    header,
    image,
    buffer,
    last
} skip {
    codec
});

/// `count` bytes of the file `handle` at `offset`, or None when they
/// can't be read.
fn read_at(cpu: &mut Cpu, handle: u32, offset: u32, count: u32) -> Option<Vec<u8>> {
    kernel32::seek_file(cpu, handle, offset as i64, 0).ok()?;
    let mut bytes = Vec::with_capacity(count as usize);
    while (bytes.len() as u32) < count {
        let chunk = kernel32::read_file(cpu, handle, count - bytes.len() as u32).ok()?;
        if chunk.is_empty() {
            break;
        }
        bytes.extend_from_slice(&chunk);
    }
    Some(bytes)
}

/// Whether `handler` (null for the default) is the AVI file handler,
/// the one that is built in. Windows 98 SE's WAVE file handler isn't, and
/// a program that asks for it ends with a message that says so. Other
/// classes aren't registered (REGDB_E_CLASSNOTREG, as Windows 98 SE gives
/// for an unknown one), or the error is `Err`.
fn standard_handler(cpu: &mut Cpu, handler: u32) -> Result<(), Option<u32>> {
    if handler == 0 {
        return Ok(());
    }
    match Guid::read(cpu, handler) {
        Some(CLSID_AVIFILE) => Ok(()),
        Some(CLSID_WAVFILE) => Err(crate::win32::not_written(
            cpu,
            DLL.name,
            "AVIFileOpen's WAVE file handler",
            com::REGDB_E_CLASSNOTREG,
        )),
        _ => Err(Some(com::REGDB_E_CLASSNOTREG)),
    }
}

fn avi_file_open(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    open_file(cpu, args, false)
}

fn avi_file_open_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    open_file(cpu, args, true)
}

/// AVIFileOpenA/W(file, name, mode, handler): an IAVIFile of the AVI file
/// `name`, or with OF_CREATE a new file to write
/// (`create_file`).
fn open_file(cpu: &mut Cpu, args: &[u32], wide: bool) -> Option<u32> {
    let &[out, name, mode, handler] = args else {
        unreachable!()
    };
    if out == 0 || name == 0 {
        return Some(AVIERR_BADPARAM);
    }
    write_32(cpu, out, 0);
    // Only the standard AVI handler is built in. Reject an unavailable
    // handler before OF_CREATE can make a file.
    if let Err(error) = standard_handler(cpu, handler) {
        return error;
    }
    // Windows 98's AVIFileOpenW converts the name to the ANSI code page
    // and opens that, as the file functions take one char per byte.
    let path = if wide {
        let units = kernel32::read_wide_string(cpu, name)?;
        crate::dosstr::from_bytes(&kernel32::wide_to_ansi(cpu, &units))
    } else {
        crate::win32::user32::string_at(cpu, name)?
    };
    if mode & OF_CREATE != 0 {
        return Some(create_file(cpu, out, &path));
    }
    // What Windows 98 SE lets other opens of the file do, in this process
    // and in others (tests/win32/data/avi-open-win98.md): compatibility
    // mode and the values above OF_SHARE_DENY_NONE share reads and
    // writes. It also lets this process open the file again with
    // OF_SHARE_EXCLUSIVE after a compatibility-mode open, which isn't
    // done here.
    let share = match mode & 0x70 {
        0x10 => 0,
        0x30 => kernel32::FILE_SHARE_WRITE,
        0x20 => kernel32::FILE_SHARE_READ,
        _ => kernel32::FILE_SHARE_READ | kernel32::FILE_SHARE_WRITE,
    };
    // Parsing needs read access even for OF_WRITE. Reserve write access
    // when asked, but only OF_CREATE starts a new stream writer.
    let mut access = kernel32::GENERIC_READ;
    if mode & (OF_WRITE | OF_READWRITE) != 0 {
        access |= kernel32::GENERIC_WRITE;
    }
    let Ok(handle) = kernel32::open_handle(cpu, &path, access, share, kernel32::OPEN_EXISTING)
    else {
        return Some(AVIERR_FILEOPEN);
    };
    let len = kernel32::seek_file(cpu, handle, 0, 2).unwrap_or(0);
    let parsed = avi::parse(len, &mut |at, n| read_at(cpu, handle, at, n));
    let avi = match parsed {
        Ok(avi) => avi,
        Err(e) => {
            kernel32::files::close(cpu, handle);
            return Some(match e {
                avi::Error::Read => AVIERR_FILEREAD,
                avi::Error::Format => AVIERR_BADFORMAT,
            });
        }
    };
    let streams = vec![0; avi.streams.len()];
    let file_name = path.rsplit(['\\', '/']).next().unwrap_or("").to_string();
    let slot = super::free_slot(files(cpu));
    let Some(iface) = com::new_interface(cpu, dll_index(), IAVIFILE, slot as u32 + 1, 0) else {
        kernel32::files::close(cpu, handle);
        return Some(AVIERR_MEMORY);
    };
    files(cpu)[slot] = Some(AviFile {
        handle,
        avi,
        name: file_name,
        refs: 1,
        iface,
        streams,
        writer: Since(None),
    });
    write_32(cpu, out, iface);
    Some(AVIERR_OK)
}

/// AVIFILECAPS_CANWRITE, which a file opened to write has as well.
const AVIFILECAPS_CANWRITE: u32 = 2;
/// E_UNEXPECTED, which Windows 98 SE's AVIStreamWrite gives a stream
/// with no format yet, and AVIERR_FILEWRITE.
const E_UNEXPECTED: u32 = 0x8000_FFFF;
const AVIERR_FILEWRITE: u32 = avierr(110);

/// Whether the file in `slot` was opened to write.
fn writing(cpu: &mut Cpu, slot: usize) -> bool {
    file(cpu, slot).writer.is_some()
}

/// A write to the file in `slot`, which isn't a new one. Windows 98 SE's
/// AVIStreamWrite edits a file that was there before when it was opened
/// with write access (tests/win32/data/avi-open-win98.md). Editing isn't
/// written here, so the program ends with a message that says so. A file
/// opened to read gives AVIERR_READONLY, as Wine's does; no probe has
/// checked that, nor AVIStreamSetFormat on such files.
fn not_editable(cpu: &mut Cpu, slot: usize, what: &str) -> Option<u32> {
    let handle = file(cpu, slot).handle;
    if kernel32::files::writable(cpu, handle) {
        return crate::win32::not_written(cpu, DLL.name, what, AVIERR_UNSUPPORTED);
    }
    Some(AVIERR_READONLY)
}

/// AVIFileOpenA/W with OF_CREATE: the file `path`, opened to write,
/// made empty if it isn't there. Windows 98 SE holds it with no sharing,
/// whatever the mode asks for, and a release with no stream leaves a
/// file that was there as it was (tests/win32/data/avi-open-win98.md).
/// The last release writes headers and an index if the file has
/// streams. Over a file that was there, `finish` then cuts it after the
/// index; no probe has checked that case yet.
fn create_file(cpu: &mut Cpu, out: u32, path: &str) -> u32 {
    let Ok(handle) = kernel32::open_handle(
        cpu,
        path,
        kernel32::GENERIC_READ | kernel32::GENERIC_WRITE,
        0,
        kernel32::OPEN_ALWAYS,
    ) else {
        return AVIERR_FILEOPEN;
    };
    let file_name = path.rsplit(['\\', '/']).next().unwrap_or("").to_string();
    let slot = super::free_slot(files(cpu));
    let Some(iface) = com::new_interface(cpu, dll_index(), IAVIFILE, slot as u32 + 1, 0) else {
        kernel32::files::close(cpu, handle);
        return AVIERR_MEMORY;
    };
    files(cpu)[slot] = Some(AviFile {
        handle,
        avi: Avi::default(),
        name: file_name,
        refs: 1,
        iface,
        streams: vec![],
        writer: Since(Some(Writer::default())),
    });
    write_32(cpu, out, iface);
    AVIERR_OK
}

/// AVIFileCreateStreamA(file, out, info): a new stream of the file,
/// from an AVISTREAMINFOA.
fn avi_file_create_stream_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(create_stream(cpu, args, false))
}

/// AVIFileCreateStreamW and IAVIFile::CreateStream(file, out, info),
/// from an AVISTREAMINFOW.
fn file_create_stream_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(create_stream(cpu, args, true))
}

/// A new stream of a file opened to write, its header made from the
/// AVISTREAMINFO at `info` (`writer::stream_header`) and its name from
/// the info's. Windows 98 SE takes any info, a scale of 0 included, and
/// a new stream after frames of the others are written; the stream
/// stays in the file after its release. Its IAVIStream holds a
/// reference to the file.
fn create_stream(cpu: &mut Cpu, args: &[u32], wide: bool) -> u32 {
    let &[this, out, info] = args else {
        unreachable!()
    };
    if out == 0 || info == 0 {
        return AVIERR_BADPARAM;
    }
    write_32(cpu, out, 0);
    let Some((slot, None)) = object(cpu, this) else {
        return AVIERR_BADHANDLE;
    };
    if !writing(cpu, slot) {
        // Windows 98 SE gives AVIERR_UNSUPPORTED for a file that was
        // there before, opened with write access.
        let handle = file(cpu, slot).handle;
        return if kernel32::files::writable(cpu, handle) {
            AVIERR_UNSUPPORTED
        } else {
            AVIERR_READONLY
        };
    }
    let size = if wide { AVISTREAMINFOW } else { AVISTREAMINFOA };
    if !cpu.bus.guest_probe(info, size, false) {
        return AVIERR_BADPARAM;
    }
    let mut bytes = vec![0; size];
    cpu.bus.guest_read_bytes(info, &mut bytes);
    let name = if wide {
        let units: Vec<u16> = bytes[76..]
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&c| c != 0)
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        let end = bytes[76..].iter().position(|&b| b == 0).unwrap_or(63);
        crate::dosstr::from_bytes(&bytes[76..76 + end])
    };
    let stream = avi::Stream {
        header: writer::stream_header(&bytes),
        format: vec![],
        name,
        chunks: vec![],
    };
    let Some(iface) = com::new_interface(cpu, dll_index(), IAVISTREAM, slot as u32 + 1, 4) else {
        return AVIERR_MEMORY;
    };
    let f = file(cpu, slot);
    let n = f.avi.streams.len();
    f.avi.streams.push(stream);
    f.streams.push(iface);
    f.refs += 1;
    cpu.bus.guest_write_32(iface + com::HEADER, n as u32);
    write_32(cpu, out, iface);
    AVIERR_OK
}

/// AVIStreamSetFormat and IAVIStream::SetFormat(stream, position,
/// format, size). The first format of a stream is taken whatever its
/// size; after it, Windows 98 SE refuses any other with
/// AVIERR_UNSUPPORTED, before frames are written and after. The same
/// bytes again are taken, as Wine takes them. A video stream's frame
/// grows to the format's size, and a sound stream's samples are its
/// blocks (nBlockAlign), as in Wine.
fn stream_set_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, _, format, size] = args else {
        unreachable!()
    };
    let Some((slot, n)) = stream(cpu, this) else {
        return Some(AVIERR_BADHANDLE);
    };
    if format == 0 || size as i32 <= 0 || !cpu.bus.guest_probe(format, size as usize, false) {
        return Some(AVIERR_BADPARAM);
    }
    if !writing(cpu, slot) {
        return not_editable(cpu, slot, "AVIStreamSetFormat on a file that was there before");
    }
    let mut bytes = vec![0; size as usize];
    cpu.bus.guest_read_bytes(format, &mut bytes);
    let s = &mut file(cpu, slot).avi.streams[n];
    if !s.format.is_empty() {
        return Some(if s.format == bytes {
            AVIERR_OK
        } else {
            AVIERR_UNSUPPORTED
        });
    }
    let le32 = |b: &[u8], at: usize| {
        b.get(at..at + 4)
            .map(|v| u32::from_le_bytes(v.try_into().unwrap()))
    };
    match s.kind() {
        STREAMTYPE_VIDEO => {
            let short = |h: &[u8], at: usize| i16::from_le_bytes([h[at], h[at + 1]]) as i32;
            if let (Some(w), Some(h)) = (le32(&bytes, 4), le32(&bytes, 8)) {
                let (left, top) = (short(&s.header, 48), short(&s.header, 50));
                if short(&s.header, 52) - left < w as i32 {
                    let right = (left + w as i32) as i16;
                    s.header[52..54].copy_from_slice(&right.to_le_bytes());
                }
                if short(&s.header, 54) - top < h as i32 {
                    let bottom = (top + h as i32) as i16;
                    s.header[54..56].copy_from_slice(&bottom.to_le_bytes());
                }
            }
        }
        STREAMTYPE_AUDIO => {
            if let Some(align) = bytes.get(12..14) {
                let align = u16::from_le_bytes([align[0], align[1]]) as u32;
                s.header[44..48].copy_from_slice(&align.to_le_bytes());
            }
        }
        _ => {}
    }
    s.format = bytes;
    Some(AVIERR_OK)
}

/// AVIStreamWrite and IAVIStream::Write(stream, start, samples, buffer,
/// size, flags, written, bytes): a chunk of `size` bytes put at the end
/// of the file's chunks, as Windows 98 SE writes it.
///
/// - A stream with no format yet gives E_UNEXPECTED.
/// - `start` -1 is the end of the stream. A first chunk elsewhere sets
///   the stream's start, as in Wine.
/// - A video stream takes one sample a call, at its end or past it:
///   empty chunks (`nndc`, not key frames) fill the samples skipped. One
///   before its end gives AVIERR_UNSUPPORTED.
/// - A stream of samples of fixed size takes them only at its end, and
///   only as many as `size` holds, as in Wine.
///
/// The counts written go to `written` and `bytes` only when it succeeds,
/// as in the probe.
fn stream_write(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, start, samples, buffer, size, flags, written, bytes] = args else {
        unreachable!()
    };
    let Some((slot, n)) = stream(cpu, this) else {
        return Some(AVIERR_BADHANDLE);
    };
    let (start, samples, size) = (start as i32, samples as i32, size as i32);
    if size < 0 || (buffer == 0 && (size > 0 || samples > 0)) {
        return Some(AVIERR_BADPARAM);
    }
    if buffer != 0 && !cpu.bus.guest_probe(buffer, size as usize, false) {
        return Some(AVIERR_BADPARAM);
    }
    if !writing(cpu, slot) {
        return not_editable(cpu, slot, "AVIStreamWrite to a file that was there before");
    }
    let s = &file(cpu, slot).avi.streams[n];
    if s.format.is_empty() {
        return Some(E_UNEXPECTED);
    }
    let sample_size = u32::from_le_bytes(s.header[44..48].try_into().unwrap());
    let mut next = s.start() as i64 + s.length() as i64;
    let start = if start == -1 { next } else { start as i64 };
    if s.chunks.is_empty() && start != next {
        let s = &mut file(cpu, slot).avi.streams[n];
        s.header[28..32].copy_from_slice(&(start as u32).to_le_bytes());
        next = start;
    }
    let mut gap = 0;
    if sample_size != 0 {
        if start != next {
            return Some(AVIERR_UNSUPPORTED);
        }
        if samples as i64 * sample_size as i64 != size as i64 {
            return Some(AVIERR_BADPARAM);
        }
    } else if samples > 1 || start < next {
        return Some(AVIERR_UNSUPPORTED);
    } else {
        gap = start - next;
    }
    let mut data = vec![0; size as usize];
    cpu.bus.guest_read_bytes(buffer, &mut data);
    for _ in 0..gap {
        if !write_chunk(cpu, slot, n, &[], 0, 1) {
            return Some(AVIERR_FILEWRITE);
        }
    }
    let count = if sample_size != 0 { samples.max(0) as u32 } else { 1 };
    if !write_chunk(cpu, slot, n, &data, flags, count) {
        return Some(AVIERR_FILEWRITE);
    }
    write_32(cpu, written, samples as u32);
    write_32(cpu, bytes, size as u32);
    Some(AVIERR_OK)
}

/// Put a chunk of `data` of the stream `n` after the file's last one,
/// with the index's `flags`, and count `samples` more samples in the
/// stream. Before the file's first chunk, the place for the headers is
/// kept as they are then (`writer::data_start`). False if the file
/// can't be written.
fn write_chunk(
    cpu: &mut Cpu,
    slot: usize,
    n: usize,
    data: &[u8],
    flags: u32,
    samples: u32,
) -> bool {
    let f = file(cpu, slot);
    if f.writer.as_ref().is_some_and(|w| w.data == 0) {
        let headers = writer::header_list(&f.avi).len() as u32;
        let w = f.writer.as_mut().expect("a file opened to write");
        w.data = writer::data_start(headers);
        w.end = w.data;
    }
    let w = f.writer.as_mut().expect("a file opened to write");
    let at = w.end;
    let s = &f.avi.streams[n];
    let mut bytes = writer::movi_id(s, n as u32, data.len() as u32).to_vec();
    bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
    bytes.extend_from_slice(data);
    if data.len() % 2 == 1 {
        bytes.push(0);
    }
    let handle = f.handle;
    if !write_at(cpu, handle, at, &bytes) {
        return false;
    }
    let f = file(cpu, slot);
    let w = f.writer.as_mut().expect("a file opened to write");
    w.end = at + bytes.len() as u32;
    w.index.push(Entry {
        stream: n as u32,
        flags,
        at,
        size: data.len() as u32,
    });
    let s = &mut f.avi.streams[n];
    s.chunks.push(avi::Chunk {
        offset: at + 8,
        size: data.len() as u32,
        flags: flags & avi::AVIIF_KEYFRAME,
    });
    let length = s.length() + samples;
    s.header[32..36].copy_from_slice(&length.to_le_bytes());
    let buffer = writer::buffer_size(s);
    s.header[36..40].copy_from_slice(&buffer.to_le_bytes());
    true
}

/// Write `bytes` to the file `handle` at `at`.
fn write_at(cpu: &mut Cpu, handle: u32, at: u32, bytes: &[u8]) -> bool {
    kernel32::seek_file(cpu, handle, at as i64, 0).is_ok()
        && kernel32::write_file(cpu, handle, bytes).is_ok_and(|n| n as usize == bytes.len())
}

/// The last release of a file opened to write: its headers, the JUNK
/// before its chunks, the movi list's header, and its index after
/// them. Headers that grew past the place kept for them, with a stream
/// made after the first chunk, move the chunks on to the next place
/// that holds them.
fn finish(cpu: &mut Cpu, f: &mut AviFile) {
    // Releasing a new file without adding any streams leaves it empty
    // on Windows 98 SE (tests/win32/data/avi-open-win98.md).
    if f.avi.streams.is_empty() {
        return;
    }
    let headers = writer::header_list(&f.avi);
    let Some(w) = f.writer.as_mut() else {
        return;
    };
    let fits = writer::data_start(headers.len() as u32);
    if w.data == 0 {
        w.data = fits;
        w.end = fits;
    } else if fits > w.data {
        // Chunks that can't be read back whole aren't moved, and the
        // headers aren't written over them.
        let count = w.end - w.data;
        let Some(moved) = read_at(cpu, f.handle, w.data, count) else {
            return;
        };
        let by = fits - w.data;
        if moved.len() != count as usize || !write_at(cpu, f.handle, fits, &moved) {
            return;
        }
        for e in &mut w.index {
            e.at += by;
        }
        for s in &mut f.avi.streams {
            for c in &mut s.chunks {
                c.offset += by;
            }
        }
        w.data = fits;
        w.end += by;
    }
    let w = f.writer.as_ref().expect("a file opened to write");
    let head = writer::head(&headers, w.data, w.end, w.index.len() as u32);
    let tail = writer::tail(&f.avi, &w.index, w.data, w.end);
    let end = w.end;
    write_at(cpu, f.handle, 0, &head);
    if write_at(cpu, f.handle, end, &tail) {
        // A file made over one that was there ends with the index (no
        // probe has checked this).
        kernel32::files::set_size(cpu, f.handle, end + tail.len() as u32);
    }
}

/// AVIStreamOpenFromFileA(stream, name, type, n, mode, handler): the
/// `n`th stream of type `type` (any type for 0) of the AVI file `name`.
/// As in Wine's api.c, the file is opened, the stream taken from it and
/// the file released, so the stream holds the file's only reference and
/// its release closes the file.
fn avi_stream_open_from_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[out, name, kind, n, mode, handler] = args else {
        unreachable!()
    };
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(AVIERR_BADPARAM);
    }
    // Unlike AVIFileOpen, these calls leave the stream pointer alone
    // when the file can't be opened (tests/win32/data/avi-open-win98.md).
    if let Err(error) = standard_handler(cpu, handler) {
        return error;
    }
    // The file's interface goes where the stream's will.
    let before = cpu.bus.guest_read_32(out);
    let opened = avi_file_open(cpu, &[out, name, mode, 0])?;
    let file = cpu.bus.guest_read_32(out);
    if opened != AVIERR_OK || file == 0 {
        write_32(cpu, out, before);
        return Some(opened);
    }
    let result = file_get_stream(cpu, &[file, out, kind, n])?;
    release(cpu, file);
    Some(result)
}

/// AddRef of a file or a stream: the count of the file's references.
fn add_ref(cpu: &mut Cpu, this: u32) -> u32 {
    let Some((slot, _)) = object(cpu, this) else {
        return 0;
    };
    let f = file(cpu, slot);
    f.refs += 1;
    f.refs
}

/// Release of a file or a stream: the file is closed and its interfaces
/// freed when the count reaches 0.
fn release(cpu: &mut Cpu, this: u32) -> u32 {
    let Some((slot, _)) = object(cpu, this) else {
        return 0;
    };
    let f = file(cpu, slot);
    f.refs -= 1;
    if f.refs > 0 {
        return f.refs;
    }
    let mut f = files(cpu)[slot].take().expect("an open AVI file");
    finish(cpu, &mut f);
    kernel32::files::close(cpu, f.handle);
    for iface in std::iter::once(f.iface).chain(f.streams.iter().copied()) {
        if iface != 0 {
            com::free_interface(cpu, iface);
        }
    }
    0
}

fn file_add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(add_ref(cpu, args[0]))
}

fn file_release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(release(cpu, args[0]))
}

fn stream_add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(add_ref(cpu, args[0]))
}

fn stream_release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(release(cpu, args[0]))
}

/// QueryInterface of a file: IUnknown and IAVIFile are it.
fn file_query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    query_interface(cpu, args, IID_IAVIFILE, add_ref)
}

/// QueryInterface of a stream: IUnknown and IAVIStream are it.
fn stream_query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    query_interface(cpu, args, IID_IAVISTREAM, add_ref)
}

/// QueryInterface(this, iid, out) of an interface whose only other name
/// is `own`, which `add_ref` counts a reference of.
fn query_interface(
    cpu: &mut Cpu,
    args: &[u32],
    own: Guid,
    add_ref: fn(&mut Cpu, u32) -> u32,
) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    let Some(iid) = Guid::read(cpu, iid) else {
        return Some(com::E_POINTER);
    };
    if out == 0 {
        return Some(com::E_POINTER);
    }
    if iid == com::IID_IUNKNOWN || iid == own {
        add_ref(cpu, this);
        write_32(cpu, out, this);
        return Some(com::S_OK);
    }
    write_32(cpu, out, 0);
    Some(com::E_NOINTERFACE)
}

/// AVIFileGetStream and IAVIFile::GetStream(file, out, type, n): the
/// IAVIStream of the `n`th stream of type `type` (of any type for 0).
fn file_get_stream(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, out, kind, n] = args else {
        unreachable!()
    };
    if out == 0 {
        return Some(AVIERR_BADPARAM);
    }
    write_32(cpu, out, 0);
    let Some((slot, None)) = object(cpu, this) else {
        return Some(AVIERR_BADHANDLE);
    };
    let found = file(cpu, slot)
        .avi
        .streams
        .iter()
        .enumerate()
        .filter(|(_, s)| kind == 0 || s.kind() == kind)
        .nth(n as usize)
        .map(|(i, _)| i);
    let Some(stream) = found else {
        return Some(AVIERR_NODATA);
    };
    let mut iface = file(cpu, slot).streams[stream];
    if iface == 0 {
        let Some(new) = com::new_interface(cpu, dll_index(), IAVISTREAM, slot as u32 + 1, 4) else {
            return Some(AVIERR_MEMORY);
        };
        cpu.bus.guest_write_32(new + com::HEADER, stream as u32);
        file(cpu, slot).streams[stream] = new;
        iface = new;
    }
    file(cpu, slot).refs += 1;
    write_32(cpu, out, iface);
    Some(AVIERR_OK)
}

/// The stream an IAVIStream is, as (file, stream).
fn stream(cpu: &mut Cpu, this: u32) -> Option<(usize, usize)> {
    match object(cpu, this)? {
        (slot, Some(s)) if s < file(cpu, slot).avi.streams.len() => Some((slot, s)),
        _ => None,
    }
}

/// The stream's AVISTREAMINFO, as Wine's handler fills it from the
/// stream's header, its name in `wide` or ANSI characters. Its
/// dwSampleSize is the size its samples are read by (avi.rs).
fn stream_info(cpu: &mut Cpu, slot: usize, n: usize, wide: bool) -> Vec<u8> {
    let f = file(cpu, slot);
    // Windows 98 SE gives a stream of a file opened to write no caps.
    let caps = if f.writer.is_some() {
        0
    } else {
        AVIFILECAPS_CANREAD
    };
    let s = &f.avi.streams[n];
    let h = &s.header;
    let mut info = vec![0u8; if wide { AVISTREAMINFOW } else { AVISTREAMINFOA }];
    let put = |info: &mut Vec<u8>, at: usize, v: u32| {
        info[at..at + 4].copy_from_slice(&v.to_le_bytes());
    };
    let field = |at: usize| u32::from_le_bytes([h[at], h[at + 1], h[at + 2], h[at + 3]]);
    put(&mut info, 0, field(0));
    put(&mut info, 4, field(4));
    put(&mut info, 8, field(8));
    put(&mut info, 12, caps);
    info[16..20].copy_from_slice(&h[12..16]);
    put(&mut info, 20, field(20));
    put(&mut info, 24, field(24));
    put(&mut info, 28, field(28));
    put(&mut info, 32, field(32));
    put(&mut info, 36, field(16));
    let largest = s.chunks.iter().map(|c| c.size).max().unwrap_or(0);
    put(&mut info, 40, largest);
    put(&mut info, 44, field(40));
    put(&mut info, 48, s.sample_size());
    // rcFrame, from the header's 16-bit one, or the frame's size.
    let short = |at: usize| i16::from_le_bytes([h[at], h[at + 1]]) as i32;
    let mut rect = [short(48), short(50), short(52), short(54)];
    if (rect[2] <= rect[0] || rect[3] <= rect[1]) && s.kind() == STREAMTYPE_VIDEO {
        let fmt = &s.format;
        if fmt.len() >= 12 {
            let w = i32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]);
            let h = i32::from_le_bytes([fmt[8], fmt[9], fmt[10], fmt[11]]);
            rect = [0, 0, w, h.abs()];
        }
    }
    for (i, v) in rect.iter().enumerate() {
        put(&mut info, 52 + 4 * i, *v as u32);
    }
    // The name: the file's strn, or "file Video #1" as Wine makes it.
    let name = if s.name.is_empty() {
        let kind = s.kind();
        let count = f.avi.streams[..=n]
            .iter()
            .filter(|o| o.kind() == kind)
            .count();
        let what = match kind {
            STREAMTYPE_VIDEO => "Video".to_string(),
            STREAMTYPE_AUDIO => "Audio".to_string(),
            k => String::from_utf8_lossy(&k.to_le_bytes()).into_owned(),
        };
        format!("{} {} #{}", f.name, what, count)
    } else {
        s.name.clone()
    };
    if wide {
        for (i, c) in name.encode_utf16().take(63).enumerate() {
            info[76 + 2 * i..78 + 2 * i].copy_from_slice(&c.to_le_bytes());
        }
    } else {
        let bytes = crate::dosstr::to_bytes(&name);
        let len = bytes.len().min(63);
        info[76..76 + len].copy_from_slice(&bytes[..len]);
    }
    info
}

/// Write `info` at `at`, as much of it as `size` bytes hold.
pub(crate) fn give_info(cpu: &mut Cpu, at: u32, size: u32, info: &[u8]) -> u32 {
    if (size as i32) < 0 {
        return AVIERR_BADSIZE;
    }
    let n = (size as usize).min(info.len());
    if at == 0 || !cpu.bus.guest_probe(at, n, true) {
        return AVIERR_BADPARAM;
    }
    cpu.bus.guest_write_bytes(at, &info[..n]);
    AVIERR_OK
}

/// The AVISTREAMINFOA of the stream `this`, or AVIERR_BADHANDLE for
/// what isn't one; the 16-bit AVIFILE.DLL (win16/vfw.rs) gives it in
/// its own layout.
pub(crate) fn stream_info_ansi(cpu: &mut Cpu, this: u32) -> Result<Vec<u8>, u32> {
    let (slot, n) = stream(cpu, this).ok_or(AVIERR_BADHANDLE)?;
    Ok(stream_info(cpu, slot, n, false))
}

/// AVIStreamInfoA(stream, info, size).
fn avi_stream_info_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((slot, n)) = stream(cpu, args[0]) else {
        return Some(AVIERR_BADHANDLE);
    };
    let info = stream_info(cpu, slot, n, false);
    Some(give_info(cpu, args[1], args[2], &info))
}

/// IAVIStream::Info(stream, info, size), with AVISTREAMINFOW.
fn stream_info_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((slot, n)) = stream(cpu, args[0]) else {
        return Some(AVIERR_BADHANDLE);
    };
    let info = stream_info(cpu, slot, n, true);
    Some(give_info(cpu, args[1], args[2], &info))
}

/// The file's AVIFILEINFO, as Wine's handler fills it from the main
/// header, its type's name in `wide` or ANSI characters.
fn file_info(cpu: &mut Cpu, slot: usize, wide: bool) -> Vec<u8> {
    let f = file(cpu, slot);
    // A file opened to write has the main header its streams make now,
    // no flags until its headers are written, and both caps.
    let writing = f.writer.is_some();
    let main = if writing {
        writer::main_header(&f.avi.streams)
    } else {
        f.avi.main.clone()
    };
    let m = &main;
    let field = |at: usize| u32::from_le_bytes([m[at], m[at + 1], m[at + 2], m[at + 3]]);
    let mut info = vec![0u8; if wide { AVIFILEINFOW } else { AVIFILEINFOA }];
    // MaxBytesPerSec, Flags, Caps, Streams, SuggestedBufferSize, Width,
    // Height, Scale, Rate, Length.
    let largest = f
        .avi
        .streams
        .iter()
        .flat_map(|s| s.chunks.iter().map(|c| c.size))
        .max()
        .unwrap_or(0);
    let (flags, caps) = if writing {
        (0, AVIFILECAPS_CANREAD | AVIFILECAPS_CANWRITE)
    } else {
        (field(12), AVIFILECAPS_CANREAD)
    };
    // The scale is the frame period in microseconds and the rate a
    // million, as Windows 98 SE gives them (fixtures/probe-vfw-write-win98).
    let values = [
        field(4),
        flags,
        caps,
        f.avi.streams.len() as u32,
        largest,
        field(32),
        field(36),
        field(0),
        1_000_000,
        field(16),
    ];
    for (i, v) in values.iter().enumerate() {
        info[4 * i..4 * i + 4].copy_from_slice(&v.to_le_bytes());
    }
    let kind = "AVI Default File Handler";
    if wide {
        for (i, c) in kind.encode_utf16().enumerate() {
            info[44 + 2 * i..46 + 2 * i].copy_from_slice(&c.to_le_bytes());
        }
    } else {
        info[44..44 + kind.len()].copy_from_slice(kind.as_bytes());
    }
    info
}

/// AVIFileInfoA(file, info, size).
fn avi_file_info_a(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((slot, None)) = object(cpu, args[0]) else {
        return Some(AVIERR_BADHANDLE);
    };
    let info = file_info(cpu, slot, false);
    Some(give_info(cpu, args[1], args[2], &info))
}

/// IAVIFile::Info(file, info, size), with AVIFILEINFOW.
fn file_info_w(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((slot, None)) = object(cpu, args[0]) else {
        return Some(AVIERR_BADHANDLE);
    };
    let info = file_info(cpu, slot, true);
    Some(give_info(cpu, args[1], args[2], &info))
}

/// AVIStreamReadFormat and IAVIStream::ReadFormat(stream, position,
/// format, size): the stream's format, or its size with no buffer.
fn stream_read_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, _, format, size] = args else {
        unreachable!()
    };
    let Some((slot, n)) = stream(cpu, this) else {
        return Some(AVIERR_BADHANDLE);
    };
    if size == 0 || !cpu.bus.guest_probe(size, 4, true) {
        return Some(AVIERR_BADPARAM);
    }
    let bytes = file(cpu, slot).avi.streams[n].format.clone();
    let room = cpu.bus.guest_read_32(size);
    cpu.bus.guest_write_32(size, bytes.len() as u32);
    if format == 0 {
        return Some(AVIERR_OK);
    }
    let n = (room as usize).min(bytes.len());
    if !cpu.bus.guest_probe(format, n, true) {
        return Some(AVIERR_BADPARAM);
    }
    cpu.bus.guest_write_bytes(format, &bytes[..n]);
    Some(if n < bytes.len() {
        AVIERR_BUFFERTOOSMALL
    } else {
        AVIERR_OK
    })
}

/// Copy `want` bytes of the stream `n` to `buffer` from the byte
/// `offset` of `chunk`, on across its chunks: how many there were, and
/// AVIERR_OK or the error that stopped it.
fn read_chunks(
    cpu: &mut Cpu,
    slot: usize,
    n: usize,
    (mut chunk, mut offset): (usize, u32),
    buffer: u32,
    mut want: u64,
) -> (u32, u32) {
    let handle = file(cpu, slot).handle;
    let (mut at, mut done) = (buffer, 0u32);
    while want > 0 {
        let Some(c) = file(cpu, slot).avi.streams[n].chunks.get(chunk).copied() else {
            break;
        };
        let take = want.min((c.size - offset) as u64) as u32;
        let Some(data) = read_at(cpu, handle, c.offset + offset, take) else {
            return (done, AVIERR_FILEREAD);
        };
        if data.len() as u32 != take {
            return (done, AVIERR_FILEREAD);
        }
        if !cpu.bus.guest_probe(at, take as usize, true) {
            return (done, AVIERR_BADPARAM);
        }
        cpu.bus.guest_write_bytes(at, &data);
        at += take;
        done += take;
        want -= take as u64;
        chunk += 1;
        offset = 0;
    }
    (done, AVIERR_OK)
}

/// What a read of `samples` from the sample `from` gives in a stream
/// read by blocks (`avi::Stream::block_align`), with a buffer of `room`
/// bytes or none: the chunk and the byte in it where it starts, and how
/// many bytes and samples it gives. Or the error. `samples` is
/// AVISTREAMREAD_CONVENIENT or a count of 0 or more (`block_count`).
///
/// A buffer takes whole blocks. A read runs on across the chunks, with
/// the bytes left over after a chunk's blocks, and part of a block at the
/// end isn't counted. AVISTREAMREAD_CONVENIENT is the rest of the chunk's
/// blocks. With no buffer, what is left doesn't limit the answer. A
/// buffer smaller than a block gets nothing, and no error.
///
/// Windows 98's AVIFIL32 reads so in `fixtures/probe-avi-read-win98`
/// and `fixtures/probe-avi-read-convenient`, and Windows 11's in the
/// reads the rule was first made from. The second probe has
/// AVISTREAMREAD_CONVENIENT, small buffers, no buffer, and reads at the
/// end of the data and past it, in two PCM streams, one with 2 bytes left
/// over after each chunk's blocks.
///
/// A last chunk shorter than a block, which neither system was seen to
/// give, is our own rule: it is one sample, given whole or not at all to
/// a read that starts there. A read from before it that takes its last
/// byte counts a last part of a block as a sample.
fn block_read(
    s: &avi::Stream,
    align: u32,
    from: u32,
    samples: i32,
    room: Option<u32>,
) -> Result<(usize, u32, u32, u32), u32> {
    let (chunk, offset) = s.locate_block(align, from).ok_or(AVIERR_FILEREAD)?;
    let size = s.chunks[chunk].size;
    let mut blocks = if samples == AVISTREAMREAD_CONVENIENT {
        (size / align).max(1) - offset / align
    } else {
        samples.max(0) as u32
    };
    if size < align && blocks > 0 {
        return match room {
            Some(room) if room < size => Err(AVIERR_BUFFERTOOSMALL),
            _ => Ok((chunk, 0, size, 1)),
        };
    }
    let Some(room) = room else {
        return Ok((chunk, offset, blocks.saturating_mul(align), blocks));
    };
    blocks = blocks.min(room / align);
    let want = blocks as u64 * align as u64;
    // What is left in the stream, counted until it is more than `want`.
    let mut left = (size - offset) as u64;
    for c in &s.chunks[chunk + 1..] {
        if left > want {
            break;
        }
        left += c.size as u64;
    }
    let bytes = left.min(want) as u32;
    let short = s.chunks.last().is_some_and(|c| c.size < align);
    let count = if short && bytes as u64 == left {
        bytes.div_ceil(align)
    } else {
        bytes / align
    };
    Ok((chunk, offset, bytes, count))
}

/// The count of samples of `align` bytes (blocks, or another stream's
/// fixed-size samples) that AVIStreamRead's `samples` asks for, given a
/// buffer of `size` bytes (or a size with no buffer), as Windows 98's
/// AVIFIL32 counts them in `fixtures/probe-avi-read-convenient`.
/// AVISTREAMREAD_CONVENIENT stays as it is. 0 is as many as `size` holds:
/// with a buffer, as many as fit, and with no buffer and a size of 0,
/// none. Another count below 0 is as many as 7FFFFFFFh bytes hold, which
/// a buffer then limits.
fn block_count(samples: i32, size: u32, align: u32) -> i32 {
    match samples {
        AVISTREAMREAD_CONVENIENT => samples,
        0 => (size / align).min(i32::MAX as u32) as i32,
        _ if samples < 0 => (i32::MAX as u32 / align) as i32,
        _ => samples,
    }
}

/// AVIStreamRead's error where `start` has no data: AVIERR_ERROR with a
/// `size` of 0, AVIERR_FILEREAD with any other, whether there is a buffer
/// or not, as Windows 98's AVIFIL32 does in
/// `fixtures/probe-avi-read-convenient`, past the end of each of its
/// streams.
fn past_end(size: u32) -> u32 {
    if size == 0 {
        AVIERR_ERROR
    } else {
        AVIERR_FILEREAD
    }
}

/// AVIStreamRead and IAVIStream::Read(stream, start, samples, buffer,
/// size, bytes, read): samples from `start`, as Windows 98's AVIFIL32
/// reads them in `fixtures/probe-avi-read-convenient`. With no buffer,
/// how much would be read. `bytes` and `read` may be null.
///
/// - A start before the stream's (dwStart) gives AVIERR_BADPARAM, and
///   leaves `bytes` and `read` as they were. A start with no data after
///   it gives `past_end`'s error. Every other error sets both to 0.
/// - A stream read by blocks (`block_read`) ends where its data ends,
///   whatever the header's length says.
/// - A video stream, and another of samples of variable size, has one
///   sample in each chunk, and a read gives the chunk at `start` whole,
///   whatever `samples` asks for: AVISTREAMREAD_CONVENIENT, 0, or more
///   than 1. Its data ends at its last chunk. A buffer of 0 bytes gives
///   AVIERR_ERROR, and one smaller than the chunk AVIERR_BUFFERTOOSMALL
///   with the chunk's size in `bytes` and 0 in `read`.
/// - Another stream of fixed-size samples reads across its chunks and
///   ends at the header's length, as Wine reads it. The probe has no
///   such stream, so it counts and fills a buffer by the probe's rules
///   for fixed-size samples (`block_count`, `block_read`): 0 and other
///   counts below 0 as there, and a buffer takes whole samples, so one
///   smaller than a sample gets nothing, and no error.
fn stream_read(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, start, samples, buffer, size, bytes_out, samples_out] = args else {
        unreachable!()
    };
    let Some((slot, n)) = stream(cpu, this) else {
        write_32(cpu, bytes_out, 0);
        write_32(cpu, samples_out, 0);
        return Some(AVIERR_BADHANDLE);
    };
    let s = &file(cpu, slot).avi.streams[n];
    let (first, length) = (s.start(), s.length());
    // Both are LONGs, so a bad file's dwStart can be negative.
    let Ok(from) = u32::try_from(start as i32 as i64 - first as i32 as i64) else {
        return Some(AVIERR_BADPARAM);
    };
    write_32(cpu, bytes_out, 0);
    write_32(cpu, samples_out, 0);
    let s = &file(cpu, slot).avi.streams[n];
    let samples = samples as i32;
    if let Some(align) = s.block_align() {
        let room = (buffer != 0).then_some(size);
        let count = block_count(samples, size, align);
        let (chunk, offset, bytes, count) = match block_read(s, align, from, count, room) {
            Ok(read) => read,
            Err(AVIERR_FILEREAD) => return Some(past_end(size)),
            Err(error) => return Some(error),
        };
        if buffer != 0 {
            let (done, error) = read_chunks(cpu, slot, n, (chunk, offset), buffer, bytes as u64);
            if error != AVIERR_OK {
                return Some(error);
            }
            debug_assert_eq!(done, bytes);
        }
        write_32(cpu, bytes_out, bytes);
        write_32(cpu, samples_out, count);
        return Some(AVIERR_OK);
    }
    let sample_size = s.sample_size();
    let handle = file(cpu, slot).handle;
    if sample_size != 0 {
        // `from` and not `start`: with a negative dwStart, `start` can be
        // past the end as a number below `first`.
        if from >= length {
            return Some(past_end(size));
        }
        let mut samples = match block_count(samples, size, sample_size) {
            AVISTREAMREAD_CONVENIENT => size / sample_size,
            count => count as u32,
        };
        samples = samples.min(length - from);
        if buffer != 0 {
            samples = samples.min(size / sample_size);
        }
        if samples == 0 {
            return Some(AVIERR_OK);
        }
        if buffer == 0 {
            write_32(cpu, bytes_out, samples.saturating_mul(sample_size));
            write_32(cpu, samples_out, samples);
            return Some(AVIERR_OK);
        }
        let Some(at) = file(cpu, slot).avi.streams[n].locate(from) else {
            return Some(past_end(size));
        };
        // At most `size`, as the buffer takes whole samples. Fewer where
        // the data ends before dwLength.
        let want = samples as u64 * sample_size as u64;
        let (done, error) = read_chunks(cpu, slot, n, at, buffer, want);
        if error != AVIERR_OK {
            return Some(error);
        }
        write_32(cpu, bytes_out, done);
        write_32(cpu, samples_out, done / sample_size);
        return Some(AVIERR_OK);
    }
    // One sample of its own size, whatever the count.
    let Some(c) = file(cpu, slot).avi.streams[n]
        .chunks
        .get(from as usize)
        .copied()
    else {
        return Some(past_end(size));
    };
    if buffer != 0 {
        if size == 0 {
            return Some(AVIERR_ERROR);
        }
        if size < c.size {
            write_32(cpu, bytes_out, c.size);
            return Some(AVIERR_BUFFERTOOSMALL);
        }
        let Some(data) = read_at(cpu, handle, c.offset, c.size) else {
            return Some(AVIERR_FILEREAD);
        };
        if data.len() as u32 != c.size {
            return Some(AVIERR_FILEREAD);
        }
        if !cpu.bus.guest_probe(buffer, data.len(), true) {
            return Some(AVIERR_BADPARAM);
        }
        cpu.bus.guest_write_bytes(buffer, &data);
    }
    write_32(cpu, bytes_out, c.size);
    write_32(cpu, samples_out, 1);
    Some(AVIERR_OK)
}

/// IAVIStream::FindSample and AVIStreamFindSample(stream, position,
/// flags).
fn stream_find_sample(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, position, flags] = args else {
        unreachable!()
    };
    let Some((slot, n)) = stream(cpu, this) else {
        return Some(u32::MAX);
    };
    let s = &file(cpu, slot).avi.streams[n];
    Some(find_sample(s, position as i32 as i64, flags))
}

/// The nearest sample `flags` asks for from `position`, or -1, as Wine
/// finds it: a key frame with FIND_KEY, a sample that isn't empty with
/// FIND_ANY, and with neither (nor FIND_FORMAT) `position` itself.
/// FIND_FROM_START searches forward from the stream's first sample. A
/// stream's format never changes here (avi.rs leaves palette changes
/// out), so FIND_FORMAT finds nothing.
fn find_sample(s: &avi::Stream, position: i64, flags: u32) -> u32 {
    if flags & FIND_RET != FIND_POS {
        return u32::MAX;
    }
    let first = s.start() as i64;
    let from_start = flags & FIND_FROM_START != 0;
    let position = if from_start { first } else { position };
    let forward = from_start || flags & FIND_NEXT != 0;
    let found = if flags & FIND_TYPE == 0 {
        Some(position)
    } else if flags & (FIND_KEY | FIND_ANY) == 0 {
        None
    } else if s.sample_size() != 0 {
        // Every sample of fixed size is a key one.
        (position < first + s.length() as i64).then_some(position)
    } else {
        let (at, len) = (position - first, s.chunks.len() as i64);
        let fits = |&i: &i64| {
            let c = &s.chunks[i as usize];
            if flags & FIND_KEY != 0 {
                c.flags & avi::AVIIF_KEYFRAME != 0
            } else {
                c.size != 0
            }
        };
        let found = match (at >= 0 && at < len, forward) {
            (false, _) => None,
            (true, true) => (at..len).find(fits),
            (true, false) => (0..=at).rev().find(fits),
        };
        found.map(|i| i + first)
    };
    found.filter(|&p| p >= first).map_or(u32::MAX, |p| p as u32)
}

/// The stream's header fields for the functions that read them.
fn header(cpu: &mut Cpu, this: u32) -> Option<(u32, u32, u32, u32)> {
    let (slot, n) = stream(cpu, this)?;
    let s = &file(cpu, slot).avi.streams[n];
    Some((s.start(), s.length(), s.scale(), s.rate()))
}

/// AVIStreamStart(stream): its first sample, or -1.
fn avi_stream_start(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(header(cpu, args[0]).map_or(u32::MAX, |h| h.0))
}

/// AVIStreamLength(stream): its samples, or -1.
fn avi_stream_length(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(header(cpu, args[0]).map_or(u32::MAX, |h| h.1))
}

/// AVIStreamSampleToTime(stream, sample): its time in milliseconds,
/// computed in floating point as Wine does, or -1.
fn avi_stream_sample_to_time(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((start, length, scale, rate)) = header(cpu, args[0]) else {
        return Some(u32::MAX);
    };
    if rate == 0 {
        return Some(u32::MAX);
    }
    let sample = (args[1] as i32 as i64).clamp(start as i64, start as i64 + length as i64);
    let product = sample as f32 * scale as f32 * 1000.0;
    let time = if rate / scale.max(1) < 1000 {
        product / rate as f32
    } else {
        (product + (rate - 1) as f32) / rate as f32
    };
    Some(time as i32 as u32)
}

/// AVIStreamTimeToSample(stream, time): the sample at `time`
/// milliseconds, or -1.
fn avi_stream_time_to_sample(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((start, length, scale, rate)) = header(cpu, args[0]) else {
        return Some(u32::MAX);
    };
    let time = args[1] as i32;
    if scale == 0 || time < 0 {
        return Some(u32::MAX);
    }
    let product = time as f64 * rate as f64;
    let sample = if rate / scale < 1000 {
        product / (scale as f64 * 1000.0)
    } else {
        (product + (scale as f64 * 1000.0 - 1.0)) / (scale as f64 * 1000.0)
    } as i64;
    let sample = sample.clamp(start as i64, start as i64 + length as i64);
    Some(sample as u32)
}

fn frames(cpu: &mut Cpu) -> &mut Vec<Option<GetFrame>> {
    &mut crate::win32::process(cpu).vfw.frames
}

/// The slot of the IGetFrame `this`.
fn frame_slot(cpu: &mut Cpu, this: u32) -> Option<usize> {
    let (vtable, id) = com::interface_of(cpu, dll_index(), this)?;
    let slot = (id as usize).checked_sub(1)?;
    (vtable == IGETFRAME && frames(cpu).get(slot)?.is_some()).then_some(slot)
}

fn frame(cpu: &mut Cpu, slot: usize) -> &mut GetFrame {
    frames(cpu)[slot].as_mut().expect("an open IGetFrame")
}

/// The open file the IGetFrame in `slot` reads. None once the program
/// has released the file more times than it took references, which
/// closes it under the IGetFrame's own reference.
fn frame_file(cpu: &mut Cpu, slot: usize) -> Option<usize> {
    let f = frame(cpu, slot);
    let (file_slot, iface) = (f.file, f.file_iface);
    let open = files(cpu).get(file_slot)?.as_ref()?;
    (open.iface == iface).then_some(file_slot)
}

/// Sets `slot`'s frame up for the format `wanted`, as IGetFrame::SetFormat
/// does: a BITMAPINFOHEADER, or 0 or AVIGETFRAMEF_BESTDISPLAYFMT for the
/// default. False for one it can't give, which it logs.
fn set_format(cpu: &mut Cpu, slot: usize, wanted: u32) -> bool {
    let Some(file_slot) = frame_file(cpu, slot) else {
        return false;
    };
    let stream = frame(cpu, slot).stream;
    let format = file(cpu, file_slot).avi.streams[stream].format.clone();
    if format.len() < BITMAPINFOHEADER {
        return false;
    }
    let read = |at: usize| {
        u32::from_le_bytes([format[at], format[at + 1], format[at + 2], format[at + 3]])
    };
    let (width, height, compression) = (read(4) as i32, read(8) as i32, read(16));
    let (width, height) = (width.unsigned_abs(), height.unsigned_abs());
    let source_bits = u16::from_le_bytes([format[14], format[15]]);
    let bits = if wanted == 0 || wanted == BESTDISPLAYFMT {
        // A null request asks for the codec's default. Windows 98 SE
        // gives 16-bit Microsoft Video 1 back as RGB555, not 24-bit RGB.
        // Grand Prix World copies the returned pixels as 16-bit words.
        let rgb555 = wanted == 0
            && source_bits == 16
            && matches!(&codec::upper(compression).to_le_bytes(), b"CRAM" | b"MSVC");
        if compression == BI_RGB || rgb555 {
            source_bits
        } else {
            24
        }
    } else {
        if !cpu.bus.guest_probe(wanted, BITMAPINFOHEADER, false) {
            return false;
        }
        let top_down = (cpu.bus.guest_read_32(wanted + 8) as i32) < 0;
        let kind = cpu.bus.guest_read_32(wanted + 16);
        let bits = cpu.bus.guest_read_16(wanted + 14);
        // A decoder's picture converts to 16, 24 or 32 bits, and an
        // uncompressed source goes out in its own. An 8-bit Microsoft
        // Video 1 stream's palette indexes aren't kept, so it has no
        // 8-bit output (#1234). An 8-bit Cinepak stream has none
        // either, though its samples are luma and chroma (#681) and
        // iccvid.dll gives indexes of its own palette (#2202).
        let fits = if compression == BI_RGB {
            bits == source_bits
        } else {
            matches!(bits, 16 | 24 | 32)
        };
        if top_down || kind != BI_RGB || !fits {
            cpu.bus.log_string(&format!(
                "[W32] AVIStreamGetFrameOpen: no {bits}-bit format {kind:#X}"
            ));
            return false;
        }
        bits
    };
    let source = codec::Format::parse(&format).unwrap_or_default();
    if compression != BI_RGB && !codec::supported(&source) {
        let fourcc = String::from_utf8_lossy(&compression.to_le_bytes()).into_owned();
        cpu.bus.log_string(&format!(
            "[W32] AVIStreamGetFrameOpen: no codec for {fourcc:?}"
        ));
        return false;
    }
    let Some(image) = dib_size(bits, width, height) else {
        return false;
    };
    // An uncompressed source's header goes out with its palette, and
    // its rows go out as they are, top-down ones too. A decompressed
    // DIB is bottom-up, without the colour counts of the source.
    let mut header = if compression == BI_RGB {
        format
    } else {
        let mut out = format[..BITMAPINFOHEADER].to_vec();
        out[8..12].copy_from_slice(&height.to_le_bytes());
        out[32..40].fill(0);
        out
    };
    header[0..4].copy_from_slice(&(BITMAPINFOHEADER as u32).to_le_bytes());
    header[14..16].copy_from_slice(&bits.to_le_bytes());
    header[16..20].copy_from_slice(&BI_RGB.to_le_bytes());
    header[20..24].copy_from_slice(&image.to_le_bytes());
    let Some(size) = (header.len() as u32).checked_add(image) else {
        return false;
    };
    let Some(buffer) =
        crate::win32::with_process(cpu, |p, bus| p.heap.alloc(&mut p.memory, bus, size))
    else {
        return false;
    };
    cpu.bus.guest_fill(buffer, size as usize, 0);
    cpu.bus.guest_write_bytes(buffer, &header);
    let f = frame(cpu, slot);
    let old = std::mem::replace(&mut f.buffer, buffer);
    f.compression = compression;
    f.width = width;
    f.height = height;
    f.bits = bits;
    f.header = header.len() as u32;
    f.image = image;
    f.last = -1;
    f.codec = Codec::new(&source);
    if old != 0 {
        crate::win32::with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, old));
    }
    true
}

/// AVIStreamGetFrameOpen(stream, wanted): an IGetFrame of a video
/// stream, or 0.
fn avi_stream_get_frame_open(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, wanted] = args else {
        unreachable!()
    };
    let Some((file_slot, stream_index)) = stream(cpu, this) else {
        return Some(0);
    };
    if file(cpu, file_slot).avi.streams[stream_index].kind() != STREAMTYPE_VIDEO {
        return Some(0);
    }
    let slot = super::free_slot(frames(cpu));
    let Some(iface) = com::new_interface(cpu, dll_index(), IGETFRAME, slot as u32 + 1, 0) else {
        return Some(0);
    };
    let file_iface = file(cpu, file_slot).iface;
    frames(cpu)[slot] = Some(GetFrame {
        file: file_slot,
        file_iface,
        stream: stream_index,
        iface,
        refs: 1,
        ..GetFrame::default()
    });
    file(cpu, file_slot).refs += 1;
    if !set_format(cpu, slot, wanted) {
        release_frame(cpu, iface);
        return Some(0);
    }
    Some(iface)
}

fn release_frame(cpu: &mut Cpu, this: u32) -> u32 {
    let Some(slot) = frame_slot(cpu, this) else {
        return 0;
    };
    let f = frame(cpu, slot);
    f.refs -= 1;
    if f.refs > 0 {
        return f.refs;
    }
    let file_open = frame_file(cpu, slot).is_some();
    let f = frames(cpu)[slot].take().expect("an open IGetFrame");
    if f.buffer != 0 {
        crate::win32::with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, f.buffer));
    }
    com::free_interface(cpu, f.iface);
    // Its reference to the file, through the file's own interface.
    if file_open {
        release(cpu, f.file_iface);
    }
    0
}

fn add_ref_frame(cpu: &mut Cpu, this: u32) -> u32 {
    let Some(slot) = frame_slot(cpu, this) else {
        return 0;
    };
    let f = frame(cpu, slot);
    f.refs += 1;
    f.refs
}

fn get_frame_add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(add_ref_frame(cpu, args[0]))
}

fn get_frame_release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(release_frame(cpu, args[0]))
}

/// QueryInterface of an IGetFrame: IUnknown and IGetFrame are it.
fn get_frame_query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    query_interface(cpu, args, IID_IGETFRAME, add_ref_frame)
}

/// IGetFrame::SetFormat(this, wanted, bits, x, y, dx, dy). The DIB is
/// always the frame's whole picture in a buffer of its own.
fn get_frame_set_format(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = frame_slot(cpu, args[0]) else {
        return Some(AVIERR_BADHANDLE);
    };
    if args[2] != 0 {
        return Some(AVIERR_UNSUPPORTED);
    }
    Some(if set_format(cpu, slot, args[1]) {
        AVIERR_OK
    } else {
        AVIERR_BADFORMAT
    })
}

/// AVIStreamGetFrame and IGetFrame::GetFrame(this, position): the DIB of
/// the frame at `position`, its header first, or 0. Frames are decoded
/// from the last key frame, or from the last one decoded when that is
/// nearer.
fn get_frame_get(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, position] = args else {
        unreachable!()
    };
    let Some(slot) = frame_slot(cpu, this) else {
        return Some(0);
    };
    let Some(file_slot) = frame_file(cpu, slot) else {
        return Some(0);
    };
    let stream_index = frame(cpu, slot).stream;
    // A copy's codec (after a restore) starts again.
    let restart = {
        let f = frame(cpu, slot);
        f.compression != BI_RGB && f.codec.is_empty()
    };
    let f = file(cpu, file_slot);
    let handle = f.handle;
    let s = &f.avi.streams[stream_index];
    let first = s.start() as i64;
    let wanted = position as i32 as i64 - first;
    if wanted < 0 || wanted >= s.chunks.len() as i64 {
        return Some(0);
    }
    let key = (0..=wanted)
        .rev()
        .find(|&i| s.chunks[i as usize].flags & avi::AVIIF_KEYFRAME != 0)
        .unwrap_or(0);
    let source = restart.then(|| codec::Format::parse(&s.format).unwrap_or_default());
    let f = frame(cpu, slot);
    if let Some(source) = source {
        f.codec = Codec::new(&source);
        f.last = -1;
    }
    let (compression, width, height, bits, header, image, buffer, last) = (
        f.compression,
        f.width,
        f.height,
        f.bits,
        f.header,
        f.image,
        f.buffer,
        f.last,
    );
    if last == wanted {
        return Some(buffer);
    }
    let from = if compression == BI_RGB {
        wanted
    } else if key <= last && last < wanted {
        last + 1
    } else {
        key
    };
    let mut raw = None;
    for i in from..=wanted {
        let c = file(cpu, file_slot).avi.streams[stream_index].chunks[i as usize];
        // An empty chunk repeats the frame before.
        if c.size == 0 {
            continue;
        }
        let Some(data) = read_at(cpu, handle, c.offset, c.size) else {
            return Some(0);
        };
        if compression == BI_RGB {
            raw = Some(data);
        } else if let Err(e) = frame(cpu, slot).codec.decode(&data) {
            cpu.bus
                .log_string(&format!("[W32] AVIStreamGetFrame: frame {i}: {e}"));
        }
    }
    frame(cpu, slot).last = wanted;
    let picture = if compression == BI_RGB {
        raw
    } else {
        frame(cpu, slot)
            .codec
            .picture(width, height)
            .map(|p| convert(&p, bits, width, height))
    };
    if let Some(picture) = picture {
        let n = picture.len().min(image as usize);
        cpu.bus.guest_write_bytes(buffer + header, &picture[..n]);
    }
    Some(buffer)
}

/// A 24-bit DIB in `bits` bits a pixel.
fn convert(dib: &[u8], bits: u16, width: u32, height: u32) -> Vec<u8> {
    if bits == 24 {
        return dib.to_vec();
    }
    let (w, stride) = (width as usize, dib_stride(width as i32, 24));
    let out_stride = dib_stride(width as i32, bits as u32);
    let mut out = vec![0; out_stride * height as usize];
    for (from, to) in dib
        .chunks_exact(stride)
        .zip(out.chunks_exact_mut(out_stride))
    {
        let pixels = from[..w * 3].as_chunks::<3>().0.iter();
        if bits == 16 {
            for (p, d) in pixels.zip(to.as_chunks_mut::<2>().0) {
                let [b, g, r] = p.map(|c| c as u16 >> 3);
                *d = ((r << 10) | (g << 5) | b).to_le_bytes();
            }
        } else {
            for (p, d) in pixels.zip(to.as_chunks_mut::<4>().0) {
                d[..3].copy_from_slice(p);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One blue pixel (0xFF, 0, 0 in DIB order), one white, 2 by 1.
    const DIB: [u8; 8] = [0xFF, 0, 0, 0xFF, 0xFF, 0xFF, 0, 0];

    #[test]
    fn a_dib_converts_to_16_and_32_bits() {
        assert_eq!(convert(&DIB, 24, 2, 1), DIB);
        assert_eq!(convert(&DIB, 16, 2, 1), [0x1F, 0, 0xFF, 0x7F]);
        assert_eq!(
            convert(&DIB, 32, 2, 1),
            [0xFF, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0]
        );
    }

    /// A stream that starts at sample 2, with `chunks` as (size, flags).
    fn stream(sample_size: u32, chunks: &[(u32, u32)]) -> avi::Stream {
        let mut header = vec![0; 56];
        header[28..32].copy_from_slice(&2u32.to_le_bytes());
        header[32..36].copy_from_slice(&(chunks.len() as u32).to_le_bytes());
        header[44..48].copy_from_slice(&sample_size.to_le_bytes());
        let chunks = chunks.iter().map(|&(size, flags)| avi::Chunk {
            offset: 0,
            size,
            flags,
        });
        avi::Stream {
            header,
            chunks: chunks.collect(),
            ..avi::Stream::default()
        }
    }

    const KEY: u32 = avi::AVIIF_KEYFRAME;
    const NONE: u32 = u32::MAX;

    #[test]
    fn find_sample_finds_key_frames_either_way() {
        let s = stream(0, &[(4, KEY), (4, 0), (4, 0), (4, KEY)]);
        assert_eq!(find_sample(&s, 4, FIND_KEY), 2);
        assert_eq!(find_sample(&s, 4, FIND_KEY | 4), 2);
        assert_eq!(find_sample(&s, 3, FIND_KEY | FIND_NEXT), 5);
        assert_eq!(find_sample(&s, 5, FIND_KEY | FIND_FROM_START), 2);
        // Nothing before the stream's first sample or past its last.
        assert_eq!(find_sample(&s, 1, FIND_KEY | FIND_NEXT), NONE);
        assert_eq!(find_sample(&s, 6, FIND_KEY), NONE);
    }

    #[test]
    fn find_any_skips_empty_samples() {
        let s = stream(0, &[(4, KEY), (0, 0), (0, 0), (4, 0)]);
        assert_eq!(find_sample(&s, 3, FIND_ANY | FIND_NEXT), 5);
        assert_eq!(find_sample(&s, 4, FIND_ANY), 2);
    }

    #[test]
    fn find_sample_with_no_type_gives_the_position() {
        let s = stream(0, &[(4, KEY), (0, 0)]);
        assert_eq!(find_sample(&s, 3, 0), 3);
        assert_eq!(find_sample(&s, 1, 0), NONE);
    }

    #[test]
    fn find_format_finds_nothing() {
        let s = stream(0, &[(4, KEY)]);
        assert_eq!(find_sample(&s, 2, 0x40 | FIND_FROM_START), NONE);
    }

    #[test]
    fn samples_of_fixed_size_are_all_key_samples() {
        let s = stream(2, &[(8, KEY), (8, KEY)]);
        assert_eq!(find_sample(&s, 3, FIND_KEY), 3);
        assert_eq!(find_sample(&s, 3, FIND_ANY | FIND_FROM_START), 2);
        assert_eq!(find_sample(&s, 4, FIND_KEY), NONE);
        assert_eq!(find_sample(&s, 1, FIND_KEY), NONE);
    }

    #[test]
    fn block_reads_run_into_a_short_last_chunk() {
        // Blocks of 4: samples 0 to 2 and 3 to 5, with 2 bytes left over
        // after each, and the short last chunk, 6. Our own rule: Windows
        // 11 never gives that chunk, and the Windows 98 probes have none.
        let s = stream(0, &[(14, KEY), (14, KEY), (3, KEY)]);
        let read = |from, samples, room| block_read(&s, 4, from, samples, Some(room));
        assert_eq!(read(0, 100, 1000), Ok((0, 0, 31, 8)));
        // A read that ends right before that chunk, and one that ends
        // inside it, count their whole blocks. Reading on from those
        // counts starts past the end, so it misses the last bytes.
        assert_eq!(read(0, 7, 1000), Ok((0, 0, 28, 7)));
        assert_eq!(read(5, 2, 1000), Ok((1, 8, 8, 2)));
        // The count is never more than was asked for or than fits.
        assert_eq!(read(5, 3, 1000), Ok((1, 8, 9, 3)));
        assert_eq!(read(5, 3, 11), Ok((1, 8, 8, 2)));
        // At its start, a buffer smaller than a block is enough.
        assert_eq!(read(6, 1, 3), Ok((2, 0, 3, 1)));
        assert_eq!(read(6, 1, 2), Err(AVIERR_BUFFERTOOSMALL));
        assert_eq!(read(6, 0, 3), Ok((2, 0, 0, 0)));
        assert_eq!(read(7, 1, 1000), Err(AVIERR_FILEREAD));
    }
}
