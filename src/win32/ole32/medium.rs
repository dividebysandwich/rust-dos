//! STGMEDIUMs: ReleaseStgMedium, and OleDuplicateData, which copies what
//! one holds. A STGMEDIUM is 12 bytes: the type
//! (TYMED_), what it holds (a global handle, a GDI object, a file name,
//! an interface), and an object that owns that (pUnkForRelease), or 0.
//!
//! What it frees follows the table in the documentation of
//! ReleaseStgMedium and Wine's ole32/ole2.c (LGPL 2.1 or later):
//!
//! Copyright 1995 Martin von Loewis
//! Copyright 1999 Francis Beaudet
//! Copyright 1999 Noel Borthwick

use super::task_free;
use crate::cpu::Cpu;
use crate::win32::{gdi32, kernel32};

const TYMED_NULL: u32 = 0;
const TYMED_HGLOBAL: u32 = 1;
const TYMED_FILE: u32 = 2;
const TYMED_ISTREAM: u32 = 4;
const TYMED_ISTORAGE: u32 = 8;
const TYMED_GDI: u32 = 16;
const TYMED_MFPICT: u32 = 32;
const TYMED_ENHMF: u32 = 64;

const STGMEDIUM: u32 = 12;
/// METAFILEPICT's metafile handle, after its mapping mode and extents.
const MFP_HMF: u32 = 12;
/// IUnknown::Release's place in a vtable.
const RELEASE: u32 = 2;

/// ReleaseStgMedium(medium): what the medium holds is freed as its type
/// says: a global handle, a GDI object or a metafile picture only when no
/// object owns it, a file deleted only then and its name freed either way,
/// a stream or storage released. Then the type is TYMED_NULL and the
/// owning object, if there is one, is released and cleared.
///
/// What it reads of the program's memory it reads before it frees
/// anything: a missing page runs it again from the start.
pub fn release_stg_medium(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if at == 0 || !cpu.bus.guest_probe(at, STGMEDIUM as usize, true) {
        return Some(0);
    }
    let tymed = cpu.bus.guest_read_32(at);
    let handle = cpu.bus.guest_read_32(at + 4);
    let owner = cpu.bus.guest_read_32(at + 8);
    let own = owner == 0 && handle != 0;
    let name = (tymed == TYMED_FILE && own).then(|| wide_name(cpu, handle));
    let metafile = if tymed == TYMED_MFPICT && own {
        let picture = kernel32::global_address(cpu, handle);
        (picture != 0).then(|| cpu.bus.guest_read_32(picture + MFP_HMF))
    } else {
        None
    };
    if cpu.bus.guest_faulted() {
        return None;
    }
    let mut releases = Vec::new();
    match tymed {
        TYMED_HGLOBAL if own => {
            kernel32::global_free(cpu, handle);
        }
        TYMED_FILE if handle != 0 => {
            if let Some(name) = name {
                let _ = kernel32::files::delete_file(cpu, &name);
            }
            task_free(cpu, handle);
            cpu.bus.guest_write_32(at + 4, 0);
        }
        TYMED_ISTREAM | TYMED_ISTORAGE if handle != 0 => {
            if let Some(release) = super::stream::method(cpu, handle, RELEASE) {
                releases.push((release, handle));
            }
        }
        TYMED_GDI if own => {
            gdi32::delete_object(cpu, &[handle]);
        }
        TYMED_MFPICT if own => {
            if let Some(metafile) = metafile {
                gdi32::metafile::delete_meta_file(cpu, &[metafile]);
            }
            kernel32::global_free(cpu, handle);
        }
        TYMED_ENHMF if own => {
            // DeleteEnhMetaFile, as the OLE reference's ReleaseStgMedium
            // has it for TYMED_ENHMF.
            gdi32::emf::delete_enh_meta_file(cpu, &[handle]);
        }
        _ => {}
    }
    cpu.bus.guest_write_32(at, TYMED_NULL);
    if owner != 0 {
        if let Some(release) = super::stream::method(cpu, owner, RELEASE) {
            releases.push((release, owner));
        }
        cpu.bus.guest_write_32(at + 8, 0);
    }
    super::propvariant::call_all(cpu, 0, &releases)
}

/// The clipboard formats whose data OleDuplicateData doesn't copy as a
/// block of global memory.
const CF_BITMAP: u32 = 2;
const CF_METAFILEPICT: u32 = 3;
const CF_PALETTE: u32 = 9;
const CF_ENHMETAFILE: u32 = 14;

const GMEM_MOVEABLE: u32 = 2;
/// A METAFILEPICT's size.
const METAFILEPICT: u32 = 16;

/// OleDuplicateData(handle, format, flags): a copy of the data, or 0. A
/// bitmap, a palette and a metafile are copied as the GDI objects they
/// are, and any other format as global memory, allocated with `flags`,
/// or as a moveable block without them. A metafile picture whose metafile
/// can't be copied is copied without one. As on Windows 98 SE
/// (`fixtures/probe-ole-data`).
pub fn ole_duplicate_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[handle, format, flags] = args else {
        unreachable!()
    };
    if handle == 0 {
        return Some(0);
    }
    let copy = match format & 0xFFFF {
        CF_BITMAP => crate::win32::user32::resource::copy_bitmap(cpu, handle),
        CF_PALETTE | CF_ENHMETAFILE => copy_object(cpu, handle),
        CF_METAFILEPICT => {
            let copy = copy_global(cpu, handle, flags);
            let picture = kernel32::global_address(cpu, copy);
            if picture == 0 || kernel32::global_size(cpu, copy) < METAFILEPICT {
                kernel32::global_free(cpu, copy);
                return Some(0);
            }
            let metafile = cpu.bus.guest_read_32(picture + MFP_HMF);
            let metafile = copy_object(cpu, metafile);
            cpu.bus.guest_write_32(picture + MFP_HMF, metafile);
            copy
        }
        _ => copy_global(cpu, handle, flags),
    };
    Some(copy)
}

/// Another GDI object with what the palette or metafile `handle` has, or
/// 0 for any other object.
pub(crate) fn copy_object(cpu: &mut Cpu, handle: u32) -> u32 {
    use gdi32::Kind;
    let kind = match gdi32::gdi(cpu).get(handle).map(|o| &o.kind) {
        // The copy wasn't realized.
        Some(Kind::Palette { palette }) => Kind::Palette {
            palette: gdi32::Palette {
                entries: palette.entries.clone(),
                ..Default::default()
            },
        },
        Some(kind @ Kind::MetaFile { .. }) => kind.clone(),
        // The copy is in memory, whatever file the metafile is from.
        Some(Kind::EnhMetaFile { data, .. }) => Kind::EnhMetaFile {
            data: data.clone(),
            file: String::new(),
        },
        _ => return 0,
    };
    gdi32::add(cpu, kind)
}

/// Another block with what the global memory `handle` has, or 0.
fn copy_global(cpu: &mut Cpu, handle: u32, flags: u32) -> u32 {
    let size = kernel32::global_size(cpu, handle);
    let from = kernel32::global_address(cpu, handle);
    if size == 0 || from == 0 {
        return 0;
    }
    let flags = if flags == 0 { GMEM_MOVEABLE } else { flags };
    let copy = kernel32::global_alloc(cpu, flags, size);
    let to = kernel32::global_address(cpu, copy);
    if to == 0 {
        return 0;
    }
    let mut data = vec![0; size as usize];
    cpu.bus.guest_read_bytes(from, &mut data);
    cpu.bus.guest_write_bytes(to, &data);
    copy
}

/// The file name at `at`, a Unicode string, in the ANSI code page.
fn wide_name(cpu: &mut Cpu, at: u32) -> String {
    let mut units = Vec::new();
    for i in 0..260u32 {
        let c = cpu.bus.guest_read_16(at + 2 * i);
        if c == 0 || cpu.bus.guest_faulted() {
            break;
        }
        units.push(c);
    }
    crate::dosstr::from_bytes(&kernel32::wide_to_ansi(cpu, &units))
}
