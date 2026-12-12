//! SAFEARRAYs, as Wine's oleaut32/safearray.c lays them out and Windows
//! does: a descriptor (the dimensions' count, features, the size of an
//! element, a lock count, the data's address and the bounds of each
//! dimension, the last dimension's first), with 16 bytes before it for
//! the IID of an array of interfaces or, in the last 4 of them, the
//! VARTYPE of the elements or, for an array of records, the record's
//! IRecordInfo; the elements in a block of their own. The
//! first index of SafeArrayGetElement's list varies fastest. Arrays of
//! BSTRs, VARIANTs and interfaces own what their elements hold: the
//! functions copy BSTRs, add references to interfaces and let go of them
//! as the array does. An array of records (VT_RECORD) holds the
//! records themselves, each the size its IRecordInfo gives, and copies
//! and clears them with the IRecordInfo's RecordCopy and RecordClear.
//!
//! The layout follows Wine's safearray.c (LGPL 2.1 or later):
//!
//! Copyright 1999 Sylvain St-Germain
//! Copyright 2002-2003 Marcus Meissner
//! Copyright 2003 Jon Griffiths

use crate::cpu::Cpu;
use crate::win32::com::{self, E_INVALIDARG, E_OUTOFMEMORY, Guid, S_OK};

const DISP_E_ARRAYISLOCKED: u32 = 0x8002_000D;
const DISP_E_BADINDEX: u32 = 0x8002_000B;
const E_UNEXPECTED: u32 = 0x8000_FFFF;

/// fFeatures.
const FADF_AUTO: u16 = 0x1;
const FADF_STATIC: u16 = 0x2;
const FADF_EMBEDDED: u16 = 0x4;
const FADF_FIXEDSIZE: u16 = 0x10;
const FADF_RECORD: u16 = 0x20;
const FADF_HAVEIID: u16 = 0x40;
const FADF_HAVEVARTYPE: u16 = 0x80;
const FADF_BSTR: u16 = 0x100;
const FADF_UNKNOWN: u16 = 0x200;
const FADF_DISPATCH: u16 = 0x400;
const FADF_VARIANT: u16 = 0x800;
const FADF_CREATEVECTOR: u16 = 0x2000;

const VT_UI1: u16 = 17;
const VT_BSTR: u16 = 8;
const VT_DISPATCH: u16 = 9;
const VT_VARIANT: u16 = 12;
const VT_UNKNOWN: u16 = 13;
const VT_DECIMAL: u16 = 14;
const VT_RECORD: u16 = 36;
const VT_I8: u16 = 20;
const VT_UI8: u16 = 21;
const VT_VOID: u16 = 24;
const VT_VECTOR: u16 = 0x1000;
const VT_RESERVED: u16 = 0x8000;
const VT_ARRAY: u16 = 0x2000;
const VT_BYREF: u16 = 0x4000;

/// The descriptor's fields.
const DIMS: u32 = 0;
const FEATURES: u32 = 2;
const ELEMENT: u32 = 4;
const LOCKS: u32 = 8;
const DATA: u32 = 12;
const BOUNDS: u32 = 16;
/// The bytes before the descriptor.
const PREFIX: u32 = 16;

/// The most dimensions and elements an array is given: a descriptor's
/// count of dimensions is a USHORT.
const MAX_DIMS: u32 = 0xFFFF;
const MAX_BYTES: u64 = 0x1000_0000;

/// IRecordInfo's methods, by their places in its vtable.
const RECORD_CLEAR: u32 = 4;
const RECORD_COPY: u32 = 5;
const GET_SIZE: u32 = 8;

/// Calls into the program to make after a function's work: each the
/// function, then its arguments, `this` first for a method.
pub type Calls = Vec<Vec<u32>>;

const IID_IDISPATCH: Guid = Guid::new(0x0002_0400, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

/// An array as its descriptor says.
pub struct Array {
    pub at: u32,
    pub vt: u16,
    pub element: u32,
    pub data: u32,
    /// The IRecordInfo of an array of records, else 0.
    pub record: u32,
    /// How the elements are copied and cleared, as the FADF flags alone
    /// say (VT_RECORD, VT_BSTR, VT_VARIANT, VT_DISPATCH, VT_UNKNOWN),
    /// else 0 for bytes copied as they are. A probe on Windows 98 SE
    /// (fixtures/probe-safearray-records) shows OLEAUT32 going by these
    /// flags only: an array of SafeArrayAllocDescriptorEx(VT_UNKNOWN),
    /// which has FADF_HAVEIID alone, gets no AddRef or Release.
    kind: u16,
    /// Each dimension's count of elements and lower bound, as the
    /// descriptor has them: the last dimension first.
    pub bounds: Vec<(u32, i32)>,
}

/// What an element is: its type, the IRecordInfo of a record and its
/// size in bytes.
#[derive(Clone, Copy)]
struct Ty {
    vt: u16,
    record: u32,
    size: u32,
}

impl Ty {
    /// An element of the type `vt`, which isn't a record.
    fn of(vt: u16) -> Ty {
        Ty {
            vt,
            record: 0,
            size: element_size(vt).unwrap_or(4),
        }
    }
}

impl Array {
    fn ty(&self) -> Ty {
        Ty {
            vt: self.kind,
            record: self.record,
            size: self.element,
        }
    }

    /// The count of elements.
    pub fn count(&self) -> u32 {
        self.bounds
            .iter()
            .fold(1u64, |n, &(c, _)| n.saturating_mul(c as u64))
            .min(u32::MAX as u64) as u32
    }

    /// The count of elements the data holds: none when there is no data,
    /// as after SafeArrayDestroyData or before SafeArrayAllocData.
    pub fn elements(&self) -> u32 {
        if self.data == 0 { 0 } else { self.count() }
    }
}

/// The size of an element of the type `vt`, or None for a type an array
/// can't hold.
fn element_size(vt: u16) -> Option<u32> {
    Some(match vt {
        16 | 17 => 1,
        2 | 11 | 18 => 2,
        3 | 4 | 10 | 19 | 22 | 23 | VT_BSTR | VT_DISPATCH | VT_UNKNOWN => 4,
        5 | 6 | 7 | 20 | 21 => 8,
        VT_VARIANT | 14 => 16,
        _ => return None,
    })
}

/// Whether `create` makes arrays of elements of the type `vt`, each
/// `element` bytes.
pub fn creatable(vt: u16, element: u32) -> bool {
    array_element_size(vt) == Some(element)
}

/// The size of an element of an array of the type `vt` that
/// SafeArrayCreate makes: OLEAUT32 2.40 has no 64-bit integers (VT_I8,
/// VT_UI8), and makes no arrays of them.
fn array_element_size(vt: u16) -> Option<u32> {
    if matches!(vt, 20 | 21) {
        return None;
    }
    element_size(vt)
}

fn features_of(vt: u16) -> u16 {
    match vt {
        VT_BSTR => FADF_BSTR | FADF_HAVEVARTYPE,
        VT_UNKNOWN => FADF_UNKNOWN | FADF_HAVEIID,
        VT_DISPATCH => FADF_DISPATCH | FADF_HAVEIID,
        VT_VARIANT => FADF_VARIANT | FADF_HAVEVARTYPE,
        _ => FADF_HAVEVARTYPE,
    }
}

/// The array at `at`, if a descriptor can be read there.
pub fn describe(cpu: &mut Cpu, at: u32) -> Option<Array> {
    if at < PREFIX || !cpu.bus.guest_probe(at, BOUNDS as usize, false) {
        return None;
    }
    let dims = cpu.bus.guest_read_16(at + DIMS) as u32;
    if dims == 0 || dims > MAX_DIMS || !cpu.bus.guest_probe(at, (BOUNDS + 8 * dims) as usize, false)
    {
        return None;
    }
    let features = cpu.bus.guest_read_16(at + FEATURES);
    let element = cpu.bus.guest_read_32(at + ELEMENT);
    let data = cpu.bus.guest_read_32(at + DATA);
    let bounds = (0..dims)
        .map(|i| {
            let b = at + BOUNDS + 8 * i;
            (
                cpu.bus.guest_read_32(b),
                cpu.bus.guest_read_32(b + 4) as i32,
            )
        })
        .collect();
    let record = if features & FADF_RECORD != 0 && cpu.bus.guest_probe(at - 4, 4, false) {
        cpu.bus.guest_read_32(at - 4)
    } else {
        0
    };
    let vt = if features & FADF_RECORD != 0 {
        VT_RECORD
    } else if features & FADF_BSTR != 0 {
        VT_BSTR
    } else if features & FADF_VARIANT != 0 {
        VT_VARIANT
    } else if features & FADF_DISPATCH != 0 {
        VT_DISPATCH
    } else if features & (FADF_UNKNOWN | FADF_HAVEIID) != 0 {
        // A descriptor of SafeArrayAllocDescriptorEx has the IID alone.
        VT_UNKNOWN
    } else if features & FADF_HAVEVARTYPE != 0 && cpu.bus.guest_probe(at - 4, 4, false) {
        cpu.bus.guest_read_32(at - 4) as u16
    } else {
        match element {
            1 => 17,
            2 => 2,
            8 => 5,
            16 => VT_VARIANT,
            _ => 3,
        }
    };
    let kind = if features & FADF_RECORD != 0 {
        VT_RECORD
    } else if features & FADF_BSTR != 0 {
        VT_BSTR
    } else if features & FADF_VARIANT != 0 {
        VT_VARIANT
    } else if features & FADF_DISPATCH != 0 {
        VT_DISPATCH
    } else if features & FADF_UNKNOWN != 0 {
        VT_UNKNOWN
    } else {
        0
    };
    let a = Array {
        at,
        vt,
        element,
        data,
        record,
        kind,
        bounds,
    };
    let bytes = a.count() as u64 * element as u64;
    if bytes > MAX_BYTES {
        return None;
    }
    Some(a)
}

/// A descriptor for `dims` dimensions of elements of the type `vt`, with
/// no data: its address, or 0.
fn new_descriptor(cpu: &mut Cpu, vt: u16, dims: u32) -> u32 {
    let size = PREFIX + BOUNDS + 8 * dims;
    let block = crate::win32::ole32::task_alloc(cpu, size);
    if block == 0 {
        return 0;
    }
    cpu.bus.guest_fill(block, size as usize, 0);
    let at = block + PREFIX;
    let features = features_of(vt);
    cpu.bus.guest_write_16(at + DIMS, dims as u16);
    cpu.bus.guest_write_16(at + FEATURES, features);
    cpu.bus
        .guest_write_32(at + ELEMENT, array_element_size(vt).unwrap_or(0));
    if features & FADF_HAVEIID != 0 {
        let iid = if vt == VT_DISPATCH {
            IID_IDISPATCH
        } else {
            com::IID_IUNKNOWN
        };
        cpu.bus.guest_write_bytes(block, &iid.0);
    } else {
        cpu.bus.guest_write_32(at - 4, vt as u32);
    }
    at
}

/// A new array of elements of the type `vt`, each `element` bytes (0 for
/// the type's size), with `bounds` as the descriptor has them, its
/// elements zeroed. None when `vt` can't be in an array or memory is
/// out.
pub fn create(cpu: &mut Cpu, vt: u16, element: u32, bounds: &[(u32, i32)]) -> Option<Array> {
    let size = array_element_size(vt)?;
    if element != 0 && element != size {
        return None;
    }
    if bounds.is_empty() || bounds.len() as u32 > MAX_DIMS {
        return None;
    }
    let at = new_descriptor(cpu, vt, bounds.len() as u32);
    if at == 0 {
        return None;
    }
    write_bounds(cpu, at, bounds);
    if !alloc_data(cpu, at) {
        free_descriptor(cpu, at);
        return None;
    }
    describe(cpu, at)
}

/// The features of SafeArrayAllocDescriptorEx's descriptor for elements
/// of the type `vt`, which SafeArrayCreate adds the type's own to.
fn ex_features(vt: u16) -> u16 {
    match vt {
        VT_RECORD => FADF_RECORD,
        VT_UNKNOWN | VT_DISPATCH => FADF_HAVEIID,
        _ => FADF_HAVEVARTYPE,
    }
}

/// SafeArrayAllocDescriptorEx's descriptor for `dims` dimensions of
/// elements of the type `vt`: its address, or 0.
fn new_descriptor_ex(cpu: &mut Cpu, vt: u16, dims: u32) -> u32 {
    let at = new_descriptor(cpu, vt, dims);
    if at == 0 {
        return 0;
    }
    let features = ex_features(vt);
    cpu.bus.guest_write_16(at + FEATURES, features);
    // Windows 98 SE leaves the element size 0 for every type: the
    // program or SafeArrayCreateEx sets it.
    cpu.bus.guest_write_32(at + ELEMENT, 0);
    // The IID new_descriptor wrote stays; a record's IRecordInfo comes
    // later.
    if features & FADF_RECORD != 0 {
        cpu.bus.guest_write_32(at - 4, 0);
    } else if features & FADF_HAVEVARTYPE != 0 {
        cpu.bus.guest_write_32(at - 4, vt as u32);
    }
    at
}

/// A new array of records of `size` bytes each, whose IRecordInfo is
/// `record`, with `bounds` as the descriptor has them, its records
/// zeroed. The AddRef of `record` goes into `calls`.
fn create_records(
    cpu: &mut Cpu,
    record: u32,
    size: u32,
    bounds: &[(u32, i32)],
    calls: &mut Calls,
) -> Option<Array> {
    let at = new_descriptor_ex(cpu, VT_RECORD, bounds.len() as u32);
    if at == 0 {
        return None;
    }
    cpu.bus.guest_write_32(at + ELEMENT, size);
    write_bounds(cpu, at, bounds);
    if !alloc_data(cpu, at) {
        free_descriptor(cpu, at);
        return None;
    }
    cpu.bus.guest_write_32(at - 4, record);
    if let Some(m) = crate::win32::ole32::method(cpu, record, 1) {
        calls.push(vec![m, record]);
    }
    describe(cpu, at)
}

fn write_bounds(cpu: &mut Cpu, at: u32, bounds: &[(u32, i32)]) {
    for (i, &(n, low)) in bounds.iter().enumerate() {
        let b = at + BOUNDS + 8 * i as u32;
        cpu.bus.guest_write_32(b, n);
        cpu.bus.guest_write_32(b + 4, low as u32);
    }
}

/// Give the copy `b` of the array `a` the features of `a`, but for
/// those of where its data lives, and the IID or VARTYPE before its
/// descriptor, as SafeArrayCopy does.
fn copy_features(cpu: &mut Cpu, a: &Array, b: &Array) {
    let features = cpu.bus.guest_read_16(a.at + FEATURES)
        & !(FADF_AUTO | FADF_STATIC | FADF_EMBEDDED | FADF_FIXEDSIZE);
    cpu.bus.guest_write_16(b.at + FEATURES, features);
    if features & FADF_RECORD == 0 && cpu.bus.guest_probe(a.at - PREFIX, PREFIX as usize, false) {
        let mut prefix = [0u8; PREFIX as usize];
        cpu.bus.guest_read_bytes(a.at - PREFIX, &mut prefix);
        cpu.bus.guest_write_bytes(b.at - PREFIX, &prefix);
    }
}

/// Give the array at `at` a zeroed block for its elements.
fn alloc_data(cpu: &mut Cpu, at: u32) -> bool {
    let Some(a) = describe(cpu, at) else {
        return false;
    };
    let bytes = a.count() as u64 * a.element as u64;
    if bytes > MAX_BYTES {
        return false;
    }
    let data = crate::win32::ole32::task_alloc(cpu, (bytes as u32).max(1));
    if data == 0 {
        return false;
    }
    cpu.bus.guest_fill(data, bytes as usize, 0);
    cpu.bus.guest_write_32(at + DATA, data);
    true
}

fn free_descriptor(cpu: &mut Cpu, at: u32) {
    crate::win32::ole32::task_free(cpu, at - PREFIX);
}

/// Free the array at `at`, its data and descriptor, without letting go
/// of what its elements hold (the caller has).
pub fn free(cpu: &mut Cpu, at: u32) {
    let Some(a) = describe(cpu, at) else {
        return;
    };
    let mut calls = Vec::new();
    free_data(cpu, &a, &mut calls);
    free_descriptor(cpu, at);
}

/// Free the elements' block of the array `a`, when it is the array's
/// own: the program's block of a FADF_STATIC array is zeroed instead,
/// and that of a FADF_AUTO or FADF_EMBEDDED one is left as it is, as
/// OLEAUT32 does. Whether the block was freed. The block of an array of
/// records is freed with a call after those in `calls`, its records'
/// RecordClear calls, which read it.
fn free_data(cpu: &mut Cpu, a: &Array, calls: &mut Calls) -> bool {
    let features = cpu.bus.guest_read_16(a.at + FEATURES);
    if features & FADF_STATIC != 0 && a.record != 0 {
        // Zeroed once the records are cleared.
        let bytes = a.count() as u64 * a.element as u64;
        calls.push(vec![
            crate::win32::kernel32::address_of(cpu, "RtlZeroMemory"),
            a.data,
            bytes as u32,
        ]);
        return false;
    }
    if features & FADF_STATIC != 0 {
        let bytes = a.count() as u64 * a.element as u64;
        if cpu.bus.guest_probe(a.data, bytes as usize, true) {
            cpu.bus.guest_fill(a.data, bytes as usize, 0);
        }
        return false;
    }
    if features & (FADF_AUTO | FADF_EMBEDDED) != 0 {
        return false;
    }
    if a.record != 0 {
        calls.push(crate::win32::ole32::task_free_call(cpu, a.data));
    } else {
        crate::win32::ole32::task_free(cpu, a.data);
    }
    true
}

/// Free the descriptor of the array `a`: an array of records lets go of
/// its IRecordInfo, with a call after those in `calls`.
fn free_descriptor_of(cpu: &mut Cpu, a: &Array, calls: &mut Calls) {
    if a.record == 0 {
        free_descriptor(cpu, a.at);
        return;
    }
    if let Some(m) = crate::win32::ole32::method(cpu, a.record, 2) {
        calls.push(vec![m, a.record]);
    }
    // Freed after the RecordClear calls, which may read the array, as
    // its data is.
    calls.push(crate::win32::ole32::task_free_call(cpu, a.at - PREFIX));
}

/// Let go of what the element at `at` of the type `ty` holds: the
/// Release and RecordClear calls it needs go into `calls`.
fn clear_element(cpu: &mut Cpu, ty: Ty, at: u32, calls: &mut Calls) {
    match ty.vt {
        VT_BSTR => {
            let s = cpu.bus.guest_read_32(at);
            super::free_bstr(cpu, s);
            cpu.bus.guest_write_32(at, 0);
        }
        VT_DISPATCH | VT_UNKNOWN => {
            let p = cpu.bus.guest_read_32(at);
            if let Some(m) = crate::win32::ole32::method(cpu, p, 2) {
                calls.push(vec![m, p]);
            }
            cpu.bus.guest_write_32(at, 0);
        }
        VT_VARIANT => clear_variant(cpu, at, calls),
        VT_RECORD => {
            if let Some(m) = crate::win32::ole32::method(cpu, ty.record, RECORD_CLEAR) {
                calls.push(vec![m, ty.record, at]);
            }
        }
        _ => {}
    }
}

/// VariantClear's work on the VARIANT at `at`: the Release calls it
/// needs go into `calls`.
pub fn clear_variant(cpu: &mut Cpu, at: u32, calls: &mut Calls) {
    let vt = cpu.bus.guest_read_16(at);
    if vt & VT_BYREF == 0 {
        if vt & VT_ARRAY != 0 {
            let p = cpu.bus.guest_read_32(at + 8);
            destroy(cpu, p, calls);
        } else if matches!(vt, VT_BSTR | VT_DISPATCH | VT_UNKNOWN) {
            // Windows 98 SE leaves the pointer where it was: the record
            // probe's VARIANT that VariantClear emptied of a BSTR still
            // holds a pointer after three changes that fail ("chg: I4
            // array to its own type, another VARIANT ... array other").
            // An interface's is left too, as nothing shows otherwise
            // (#4032).
            let p = cpu.bus.guest_read_32(at + 8);
            clear_element(cpu, Ty::of(vt), at + 8, calls);
            cpu.bus.guest_write_32(at + 8, p);
        } else if vt == VT_RECORD {
            clear_record(cpu, at, calls);
        }
    }
    cpu.bus.guest_write_16(at, 0);
}

/// IRecordInfo's RecordCreateCopy, by its place in the vtable.
const RECORD_CREATE_COPY: u32 = 17;

/// VariantClear's work on a VARIANT of VT_RECORD at `at`: the record's
/// RecordClear, its block freed through the task allocator, and a
/// Release of its IRecordInfo, as Windows 98 SE does, which frees the
/// block of a record the VARIANT didn't copy too. Nothing when the
/// IRecordInfo is NULL.
fn clear_record(cpu: &mut Cpu, at: u32, calls: &mut Calls) {
    let (record, info) = (
        cpu.bus.guest_read_32(at + 8),
        cpu.bus.guest_read_32(at + 12),
    );
    let method = |cpu: &mut Cpu, i| crate::win32::ole32::method(cpu, info, i);
    let Some(release) = method(cpu, 2) else {
        return;
    };
    if record != 0 {
        if let Some(m) = method(cpu, RECORD_CLEAR) {
            calls.push(vec![m, info, record]);
        }
        calls.push(crate::win32::ole32::task_free_call(cpu, record));
    }
    calls.push(vec![release, info]);
}

/// A copy, for the VARIANT `to`, of the record of the VARIANT of
/// VT_RECORD at `from`: a new block from the task allocator that
/// RecordCopy fills, and an AddRef of the IRecordInfo, which Windows 98
/// SE makes in that order after GetSize. `to` holds the 16 bytes of
/// `from` already. The size of a built-in IRecordInfo's record is known
/// here; a program's own IRecordInfo is asked for a RecordCreateCopy,
/// which allocates and copies in one call, as nothing here can wait for
/// its GetSize (VariantCopy and VariantCopyInd, which can, make the
/// calls Windows makes: `copy_record`).
fn copy_record_variant(cpu: &mut Cpu, to: u32, from: u32, calls: &mut Calls) -> bool {
    let (record, info) = (
        cpu.bus.guest_read_32(from + 8),
        cpu.bus.guest_read_32(from + 12),
    );
    if info == 0 {
        return true;
    }
    let method = |cpu: &mut Cpu, i| crate::win32::ole32::method(cpu, info, i);
    let add_ref = method(cpu, 1).map(|m| vec![m, info]);
    // With no record, the copy keeps the IRecordInfo alone, with the
    // reference that clear_record lets go of.
    if record == 0 {
        calls.extend(add_ref);
        return true;
    }
    match super::record::size_of(cpu, info) {
        Some(size) => {
            let block = crate::win32::ole32::task_alloc(cpu, size);
            cpu.bus.guest_write_32(to + 8, block);
            if block == 0 {
                cpu.bus.guest_write_32(to + 12, 0);
                return false;
            }
            cpu.bus.guest_fill(block, size as usize, 0);
            if let Some(m) = method(cpu, RECORD_COPY) {
                calls.push(vec![m, info, record, block]);
            }
        }
        None => {
            cpu.bus.guest_write_32(to + 8, 0);
            if let Some(m) = method(cpu, RECORD_CREATE_COPY) {
                calls.push(vec![m, info, record, to + 8]);
            }
        }
    }
    calls.extend(add_ref);
    true
}

/// VariantCopy's and VariantCopyInd's copy of the record at `record`,
/// whose IRecordInfo is `info`, into the VARIANT `dest`, which is
/// cleared first. A program's own IRecordInfo is called as Windows 98
/// SE calls it, GetSize, RecordCopy into a new block, AddRef, in a task;
/// a built-in one has its calls made at once.
pub fn copy_record(cpu: &mut Cpu, dest: u32, record: u32, info: u32) -> Option<u32> {
    if record != 0 && info != 0 && super::record::size_of(cpu, info).is_none() {
        let vars = vec![super::COPY_RECORD, dest, record, info];
        return crate::win32::task::start(cpu, crate::win32::task::OLEAUT32_OBJECTS, vars, 4);
    }
    let mut releases = Vec::new();
    clear_variant(cpu, dest, &mut releases);
    let mut b = [0u8; 16];
    b[..2].copy_from_slice(&VT_RECORD.to_le_bytes());
    b[8..12].copy_from_slice(&record.to_le_bytes());
    b[12..].copy_from_slice(&info.to_le_bytes());
    let scratch = crate::win32::ole32::task_alloc(cpu, 16);
    if scratch == 0 {
        return run(cpu, E_OUTOFMEMORY, releases);
    }
    cpu.bus.guest_write_bytes(scratch, &b);
    cpu.bus.guest_write_bytes(dest, &b);
    let mut calls = Vec::new();
    let ok = copy_record_variant(cpu, dest, scratch, &mut calls);
    crate::win32::ole32::task_free(cpu, scratch);
    releases.extend(calls);
    run(cpu, if ok { S_OK } else { E_OUTOFMEMORY }, releases)
}

/// `copy_record`'s task for a program's own IRecordInfo (variables: the
/// kind, the VARIANT to copy into, the record, the IRecordInfo; four
/// bytes of scratch for the size): VariantClear of the VARIANT, GetSize,
/// RecordCopy into a new block, AddRef.
pub fn copy_record_step(
    cpu: &mut Cpu,
    t: &mut crate::win32::task::Task,
) -> crate::win32::task::Next {
    use crate::win32::task::Next;
    let (dest, record, info) = (t.var(1), t.var(2), t.var(3));
    let method = |cpu: &mut Cpu, i| crate::win32::ole32::method(cpu, info, i);
    match t.step {
        0 => Next::call(super::address_of("VariantClear"), &[dest], 1),
        1 => match method(cpu, GET_SIZE) {
            Some(m) => Next::call(m, &[info, t.scratch], 2),
            None => Next::Done(E_INVALIDARG),
        },
        2 => {
            let size = cpu.bus.guest_read_32(t.scratch);
            let block = crate::win32::ole32::task_alloc(cpu, size);
            if block == 0 {
                return Next::Done(E_OUTOFMEMORY);
            }
            cpu.bus.guest_fill(block, size as usize, 0);
            cpu.bus.guest_fill(dest, 16, 0);
            cpu.bus.guest_write_16(dest, VT_RECORD);
            cpu.bus.guest_write_32(dest + 8, block);
            cpu.bus.guest_write_32(dest + 12, info);
            match method(cpu, RECORD_COPY) {
                Some(m) => Next::call(m, &[info, record, block], 3),
                None => Next::Done(E_INVALIDARG),
            }
        }
        3 => match method(cpu, 1) {
            Some(m) => Next::call(m, &[info], 4),
            None => Next::Done(S_OK),
        },
        _ => Next::Done(S_OK),
    }
}

/// Copy the element of the type `ty` at `from` to `to`, which holds
/// nothing: the AddRef and RecordCopy calls it needs go into `calls`.
/// False when memory is out.
fn copy_element(cpu: &mut Cpu, ty: Ty, to: u32, from: u32, calls: &mut Calls) -> bool {
    match ty.vt {
        VT_BSTR => {
            let s = cpu.bus.guest_read_32(from);
            let copy = super::copy_bstr(cpu, s);
            cpu.bus.guest_write_32(to, copy);
            s == 0 || copy != 0
        }
        VT_DISPATCH | VT_UNKNOWN => {
            let p = cpu.bus.guest_read_32(from);
            if let Some(m) = crate::win32::ole32::method(cpu, p, 1) {
                calls.push(vec![m, p]);
            }
            cpu.bus.guest_write_32(to, p);
            true
        }
        VT_VARIANT => copy_variant(cpu, to, from, calls),
        VT_RECORD => {
            if let Some(m) = crate::win32::ole32::method(cpu, ty.record, RECORD_COPY) {
                calls.push(vec![m, ty.record, from, to]);
            }
            true
        }
        _ => {
            let n = ty.size as usize;
            let mut b = vec![0; n];
            cpu.bus.guest_read_bytes(from, &mut b);
            cpu.bus.guest_write_bytes(to, &b);
            true
        }
    }
}

/// VariantCopy's work, from `from` to the VARIANT `to`, which holds
/// nothing: a BSTR copied, an interface with a reference added, an array
/// copied, a VT_BYREF pointer as it is.
pub fn copy_variant(cpu: &mut Cpu, to: u32, from: u32, calls: &mut Calls) -> bool {
    let vt = cpu.bus.guest_read_16(from);
    let mut b = [0; 16];
    cpu.bus.guest_read_bytes(from, &mut b);
    cpu.bus.guest_write_bytes(to, &b);
    if vt & VT_BYREF != 0 {
        return true;
    }
    if vt & VT_ARRAY != 0 {
        let p = cpu.bus.guest_read_32(from + 8);
        let copy = copy(cpu, p, calls);
        cpu.bus.guest_write_32(to + 8, copy);
        return p == 0 || copy != 0;
    }
    // A NULL BSTR's copy is an empty BSTR, as VariantCopy makes it on
    // Windows 98 SE (Wine's vartest.c, fixtures/probe-vartest-win98).
    if vt == VT_BSTR && cpu.bus.guest_read_32(from + 8) == 0 {
        let s = super::alloc(cpu, 0, 0);
        cpu.bus.guest_write_32(to + 8, s);
        return s != 0;
    }
    if matches!(vt, VT_BSTR | VT_DISPATCH | VT_UNKNOWN) {
        return copy_element(cpu, Ty::of(vt), to + 8, from + 8, calls);
    }
    if vt == VT_RECORD {
        return copy_record_variant(cpu, to, from, calls);
    }
    true
}

/// What a value of the type `vt` (VT_ARRAY for an array) at `at` holds,
/// let go of, as a field of a record: the calls it needs go into
/// `calls`.
pub fn clear_value(cpu: &mut Cpu, vt: u16, at: u32, calls: &mut Calls) {
    if vt & VT_ARRAY != 0 {
        let p = cpu.bus.guest_read_32(at);
        destroy(cpu, p, calls);
        cpu.bus.guest_write_32(at, 0);
    } else {
        clear_element(cpu, Ty::of(vt), at, calls);
    }
}

/// Copy the value of the type `vt` at `from` to `to`, which holds
/// nothing, as a field of a record: the calls it needs go into `calls`.
/// False when memory is out.
pub fn copy_value(cpu: &mut Cpu, vt: u16, to: u32, from: u32, calls: &mut Calls) -> bool {
    if vt & VT_ARRAY != 0 {
        let p = cpu.bus.guest_read_32(from);
        let c = copy(cpu, p, calls);
        cpu.bus.guest_write_32(to, c);
        p == 0 || c != 0
    } else {
        copy_element(cpu, Ty::of(vt), to, from, calls)
    }
}

/// A copy of the array at `at` and its elements, or 0.
fn copy(cpu: &mut Cpu, at: u32, calls: &mut Calls) -> u32 {
    let Some(a) = describe(cpu, at) else {
        return 0;
    };
    let b = if a.vt == VT_RECORD {
        create_records(cpu, a.record, a.element, &a.bounds, calls)
    } else {
        // The descriptor as it is, whatever the type, and a block for the
        // elements if it has one.
        let c = new_descriptor(cpu, a.vt, a.bounds.len() as u32);
        if c == 0 {
            return 0;
        }
        cpu.bus.guest_write_32(c + ELEMENT, a.element);
        write_bounds(cpu, c, &a.bounds);
        if a.data != 0 && !alloc_data(cpu, c) {
            free_descriptor(cpu, c);
            return 0;
        }
        describe(cpu, c)
    };
    let Some(b) = b else {
        return 0;
    };
    // The features the program set that SafeArrayCopy keeps, and the IID.
    copy_features(cpu, &a, &b);
    for i in 0..a.elements() {
        let (to, from) = (b.data + i * a.element, a.data + i * a.element);
        copy_element(cpu, a.ty(), to, from, calls);
    }
    b.at
}

/// SafeArrayDestroy's work: the elements let go of, the array freed.
pub(super) fn destroy(cpu: &mut Cpu, at: u32, calls: &mut Calls) {
    let Some(a) = describe(cpu, at) else {
        return;
    };
    for i in 0..a.elements() {
        clear_element(cpu, a.ty(), a.data + i * a.element, calls);
    }
    if a.data != 0 {
        free_data(cpu, &a, calls);
    }
    free_descriptor_of(cpu, &a, calls);
}

/// The place of the element at the indices at `indices` (the first
/// dimension's first), if they are in the bounds.
fn element_at(cpu: &mut Cpu, a: &Array, indices: u32) -> Option<u32> {
    let dims = a.bounds.len() as u32;
    if !cpu.bus.guest_probe(indices, 4 * dims as usize, false) {
        return None;
    }
    let mut offset = 0u64;
    let mut stride = 1u64;
    for d in 0..dims {
        let (n, low) = a.bounds[(dims - 1 - d) as usize];
        let i = cpu.bus.guest_read_32(indices + 4 * d) as i32;
        let k = i.wrapping_sub(low);
        if k < 0 || k as u32 >= n {
            return None;
        }
        offset += k as u64 * stride;
        stride *= n as u64;
    }
    Some(a.data + (offset * a.element as u64) as u32)
}

fn run(cpu: &mut Cpu, result: u32, calls: Calls) -> Option<u32> {
    crate::win32::ole32::call_list(cpu, result, &calls)
}

/// SafeArrayCreate(vt, dims, bounds): the bounds the first dimension's
/// first, which the descriptor keeps the other way round.
pub fn safe_array_create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[vt, dims, bounds] = args else {
        unreachable!()
    };
    if dims == 0 || dims > MAX_DIMS || !cpu.bus.guest_probe(bounds, 8 * dims as usize, false) {
        return Some(0);
    }
    let list: Vec<(u32, i32)> = (0..dims)
        .rev()
        .map(|i| {
            let b = bounds + 8 * i;
            (
                cpu.bus.guest_read_32(b),
                cpu.bus.guest_read_32(b + 4) as i32,
            )
        })
        .collect();
    Some(create(cpu, vt as u16, 0, &list).map_or(0, |a| a.at))
}

/// SafeArrayCreateVector(vt, lower bound, count).
pub fn safe_array_create_vector(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[vt, low, n] = args else { unreachable!() };
    let Some(a) = create(cpu, vt as u16, 0, &[(n, low as i32)]) else {
        return Some(0);
    };
    let features = cpu.bus.guest_read_16(a.at + FEATURES);
    cpu.bus
        .guest_write_16(a.at + FEATURES, features | FADF_CREATEVECTOR);
    Some(a.at)
}

/// SafeArrayDestroy(array).
pub fn safe_array_destroy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if at == 0 {
        return Some(S_OK);
    }
    if describe(cpu, at).is_none() {
        return Some(E_INVALIDARG);
    }
    if cpu.bus.guest_read_32(at + LOCKS) != 0 {
        return Some(DISP_E_ARRAYISLOCKED);
    }
    let mut calls = Vec::new();
    destroy(cpu, at, &mut calls);
    run(cpu, S_OK, calls)
}

/// SafeArrayGetDim(array).
pub fn safe_array_get_dim(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(describe(cpu, args[0]).map_or(0, |a| a.bounds.len() as u32))
}

/// SafeArrayGetElemsize(array).
pub fn safe_array_get_elemsize(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(describe(cpu, args[0]).map_or(0, |a| a.element))
}

/// SafeArrayGetUBound(array, dimension, out) and SafeArrayGetLBound: the
/// dimensions count from 1.
fn bound(cpu: &mut Cpu, args: &[u32], upper: bool) -> Option<u32> {
    let &[at, dim, out] = args else {
        unreachable!()
    };
    let Some(a) = describe(cpu, at) else {
        return Some(E_INVALIDARG);
    };
    if out == 0 {
        return Some(E_INVALIDARG);
    }
    let dims = a.bounds.len() as u32;
    if dim == 0 || dim > dims {
        return Some(DISP_E_BADINDEX);
    }
    let (n, low) = a.bounds[(dims - dim) as usize];
    let value = if upper {
        low.wrapping_add(n as i32).wrapping_sub(1)
    } else {
        low
    };
    com::write_out(cpu, out, value as u32);
    Some(S_OK)
}

pub fn safe_array_get_ubound(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    bound(cpu, args, true)
}

pub fn safe_array_get_lbound(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    bound(cpu, args, false)
}

/// SafeArrayLock(array).
pub fn safe_array_lock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if describe(cpu, at).is_none() {
        return Some(E_INVALIDARG);
    }
    let locks = cpu.bus.guest_read_32(at + LOCKS);
    if locks >= 0xFFFF {
        return Some(E_UNEXPECTED);
    }
    cpu.bus.guest_write_32(at + LOCKS, locks + 1);
    Some(S_OK)
}

/// SafeArrayUnlock(array).
pub fn safe_array_unlock(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if describe(cpu, at).is_none() {
        return Some(E_INVALIDARG);
    }
    let locks = cpu.bus.guest_read_32(at + LOCKS);
    if locks == 0 {
        return Some(E_UNEXPECTED);
    }
    cpu.bus.guest_write_32(at + LOCKS, locks - 1);
    Some(S_OK)
}

/// SafeArrayAccessData(array, out): locked, and its data's address.
pub fn safe_array_access_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, out] = args else { unreachable!() };
    if out == 0 {
        return Some(E_INVALIDARG);
    }
    let result = safe_array_lock(cpu, &[at])?;
    let data = if result == S_OK {
        cpu.bus.guest_read_32(at + DATA)
    } else {
        0
    };
    com::write_out(cpu, out, data);
    Some(result)
}

/// SafeArrayUnaccessData(array).
pub fn safe_array_unaccess_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    safe_array_unlock(cpu, args)
}

/// SafeArrayPtrOfIndex(array, indices, out).
pub fn safe_array_ptr_of_index(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, indices, out] = args else {
        unreachable!()
    };
    let Some(a) = describe(cpu, at) else {
        return Some(E_INVALIDARG);
    };
    if out == 0 || indices == 0 {
        return Some(E_INVALIDARG);
    }
    match element_at(cpu, &a, indices) {
        Some(p) => {
            com::write_out(cpu, out, p);
            Some(S_OK)
        }
        None => Some(DISP_E_BADINDEX),
    }
}

/// SafeArrayGetElement(array, indices, out): a copy of the element.
pub fn safe_array_get_element(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, indices, out] = args else {
        unreachable!()
    };
    let Some(a) = describe(cpu, at) else {
        return Some(E_INVALIDARG);
    };
    if out == 0 || !cpu.bus.guest_probe(out, a.element as usize, true) {
        return Some(E_INVALIDARG);
    }
    if indices == 0 {
        return Some(E_INVALIDARG);
    }
    let Some(p) = element_at(cpu, &a, indices) else {
        return Some(DISP_E_BADINDEX);
    };
    let mut calls = Vec::new();
    if !copy_element(cpu, a.ty(), out, p, &mut calls) {
        return run(cpu, E_OUTOFMEMORY, calls);
    }
    hold_record(cpu, &a, &mut calls);
    run(cpu, S_OK, calls)
}

/// For an array of records, an AddRef of its IRecordInfo before `calls`
/// and a Release after, as Windows 98 SE's SafeArrayGetElement and
/// SafeArrayPutElement make them around their RecordCopy.
fn hold_record(cpu: &mut Cpu, a: &Array, calls: &mut Calls) {
    if a.kind != VT_RECORD {
        return;
    }
    let method = |cpu: &mut Cpu, i| crate::win32::ole32::method(cpu, a.record, i);
    if let (Some(add), Some(release)) = (method(cpu, 1), method(cpu, 2)) {
        calls.insert(0, vec![add, a.record]);
        calls.push(vec![release, a.record]);
    }
}

/// SafeArrayPutElement(array, indices, value): the element becomes a
/// copy of the value (for BSTRs and interfaces, of what `value` points
/// to... as Windows takes them: the BSTR or interface pointer itself).
pub fn safe_array_put_element(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, indices, value] = args else {
        unreachable!()
    };
    let Some(a) = describe(cpu, at) else {
        return Some(E_INVALIDARG);
    };
    if indices == 0 {
        return Some(E_INVALIDARG);
    }
    let Some(p) = element_at(cpu, &a, indices) else {
        return Some(DISP_E_BADINDEX);
    };
    let mut calls = Vec::new();
    // AddRef the new before the old is released.
    let mut releases = Vec::new();
    let ok = match a.kind {
        // A BSTR or an interface pointer is passed as itself.
        VT_BSTR | VT_DISPATCH | VT_UNKNOWN => {
            let scratch = crate::win32::ole32::task_alloc(cpu, 4);
            if scratch == 0 {
                return Some(E_OUTOFMEMORY);
            }
            cpu.bus.guest_write_32(scratch, value);
            clear_element(cpu, a.ty(), p, &mut releases);
            let ok = copy_element(cpu, a.ty(), p, scratch, &mut calls);
            crate::win32::ole32::task_free(cpu, scratch);
            ok
        }
        _ => {
            if value == 0 || !cpu.bus.guest_probe(value, a.element as usize, false) {
                return Some(E_INVALIDARG);
            }
            // A record's RecordCopy clears the record it copies over
            // first: a RecordClear after it would clear the new one.
            if a.kind != VT_RECORD {
                clear_element(cpu, a.ty(), p, &mut releases);
            }
            copy_element(cpu, a.ty(), p, value, &mut calls)
        }
    };
    calls.extend(releases);
    hold_record(cpu, &a, &mut calls);
    run(cpu, if ok { S_OK } else { E_OUTOFMEMORY }, calls)
}

/// SafeArrayCopy(array, out): a copy with copies of its elements.
pub fn safe_array_copy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, out] = args else { unreachable!() };
    if out == 0 {
        return Some(E_INVALIDARG);
    }
    com::write_out(cpu, out, 0);
    if at == 0 {
        return Some(S_OK);
    }
    // A descriptor whose element size the program hasn't set yet.
    if cpu.bus.guest_probe(at + ELEMENT, 4, false) && cpu.bus.guest_read_32(at + ELEMENT) == 0 {
        return Some(E_INVALIDARG);
    }
    let mut calls = Vec::new();
    let copy = copy(cpu, at, &mut calls);
    if copy == 0 {
        return run(cpu, E_OUTOFMEMORY, calls);
    }
    com::write_out(cpu, out, copy);
    run(cpu, S_OK, calls)
}

/// SafeArrayGetVartype(array, out).
pub fn safe_array_get_vartype(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, out] = args else { unreachable!() };
    let Some(a) = describe(cpu, at) else {
        return Some(E_INVALIDARG);
    };
    if out == 0 || !cpu.bus.guest_probe(out, 2, true) {
        return Some(E_INVALIDARG);
    }
    cpu.bus.guest_write_16(out, a.vt);
    Some(S_OK)
}

/// SafeArrayAllocDescriptor(dims, out): a descriptor with no type and no
/// data, which the program fills in.
pub fn safe_array_alloc_descriptor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[dims, out] = args else { unreachable!() };
    if dims == 0 || dims > MAX_DIMS || out == 0 {
        return Some(E_INVALIDARG);
    }
    let at = new_descriptor(cpu, 0, dims);
    if at == 0 {
        return Some(E_OUTOFMEMORY);
    }
    // No type: the program sets the features and element size.
    cpu.bus.guest_write_16(at + FEATURES, 0);
    cpu.bus.guest_write_32(at - 4, 0);
    com::write_out(cpu, out, at);
    Some(S_OK)
}

/// SafeArrayAllocData(array).
pub fn safe_array_alloc_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if alloc_data(cpu, args[0]) {
        Some(S_OK)
    } else {
        Some(E_INVALIDARG)
    }
}

/// SafeArrayDestroyData(array): the elements let go of and their block
/// freed, if it is the array's own.
pub fn safe_array_destroy_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    let Some(a) = describe(cpu, at) else {
        return Some(E_INVALIDARG);
    };
    if cpu.bus.guest_read_32(at + LOCKS) != 0 {
        return Some(DISP_E_ARRAYISLOCKED);
    }
    let mut calls = Vec::new();
    for i in 0..a.elements() {
        clear_element(cpu, a.ty(), a.data + i * a.element, &mut calls);
    }
    if a.data != 0 && free_data(cpu, &a, &mut calls) {
        if calls.is_empty() {
            cpu.bus.guest_write_32(at + DATA, 0);
        } else {
            // The records' RecordClear still sees the data where it was,
            // as on Windows.
            let zero = crate::win32::kernel32::address_of(cpu, "RtlZeroMemory");
            calls.push(vec![zero, at + DATA, 4]);
        }
    }
    run(cpu, S_OK, calls)
}

/// SafeArrayDestroyDescriptor(array): an array of records lets go of
/// its IRecordInfo.
pub fn safe_array_destroy_descriptor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    let Some(a) = describe(cpu, at) else {
        return Some(E_INVALIDARG);
    };
    if cpu.bus.guest_read_32(at + LOCKS) != 0 {
        return Some(DISP_E_ARRAYISLOCKED);
    }
    let mut calls = Vec::new();
    free_descriptor_of(cpu, &a, &mut calls);
    run(cpu, S_OK, calls)
}

/// SafeArrayRedim(array, bound): the last dimension of the program's
/// list (the descriptor's first) gets the new bound; elements that no
/// longer fit are let go of, new ones are zeroed.
pub fn safe_array_redim(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, bound] = args else { unreachable!() };
    let Some(a) = describe(cpu, at) else {
        return Some(E_INVALIDARG);
    };
    if !cpu.bus.guest_probe(bound, 8, false) {
        return Some(E_INVALIDARG);
    }
    if cpu.bus.guest_read_32(at + LOCKS) != 0 {
        return Some(DISP_E_ARRAYISLOCKED);
    }
    let n = cpu.bus.guest_read_32(bound);
    let low = cpu.bus.guest_read_32(bound + 4);
    let old = a.elements();
    // The elements of each step of the dimension that changes: the
    // other dimensions' counts, which an empty array has too.
    let inner = a.bounds[1..]
        .iter()
        .fold(1u64, |n, &(c, _)| n.saturating_mul(c as u64))
        .min(u32::MAX as u64) as u32;
    let new = (inner as u64 * n as u64).min(u32::MAX as u64) as u32;
    if new as u64 * a.element as u64 > MAX_BYTES {
        return Some(E_OUTOFMEMORY);
    }
    let mut calls = Vec::new();
    for i in new.min(old)..old {
        clear_element(cpu, a.ty(), a.data + i * a.element, &mut calls);
    }
    let data = crate::win32::ole32::task_alloc(cpu, (new * a.element).max(1));
    if data == 0 {
        return run(cpu, E_OUTOFMEMORY, calls);
    }
    cpu.bus.guest_fill(data, (new * a.element) as usize, 0);
    let keep = (new.min(old) * a.element) as usize;
    let mut b = vec![0; keep];
    cpu.bus.guest_read_bytes(a.data, &mut b);
    cpu.bus.guest_write_bytes(data, &b);
    if a.record != 0 {
        // The records let go of are cleared where they are, first.
        calls.push(crate::win32::ole32::task_free_call(cpu, a.data));
    } else {
        crate::win32::ole32::task_free(cpu, a.data);
    }
    cpu.bus.guest_write_32(at + DATA, data);
    cpu.bus.guest_write_32(at + BOUNDS, n);
    cpu.bus.guest_write_32(at + BOUNDS + 4, low);
    run(cpu, S_OK, calls)
}

const E_POINTER: u32 = 0x8000_4003;

/// The descriptor's count of dimensions as SafeArrayAllocDescriptor
/// takes one: 1 to 65535.
fn dims_ok(dims: u32) -> bool {
    (1..=MAX_DIMS).contains(&dims)
}

/// SafeArrayAllocDescriptorEx(vt, dims, out): a descriptor with no data
/// whose features say what its elements are: an IID for interfaces
/// (IID_IUnknown, or IID_IDispatch for VT_DISPATCH), room for an
/// IRecordInfo for records, the VARTYPE for any other type, which isn't
/// checked. Its element size is the type's, 0 for a type an array can't
/// hold.
pub fn safe_array_alloc_descriptor_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[vt, dims, out] = args else {
        unreachable!()
    };
    if !dims_ok(dims) {
        return Some(E_INVALIDARG);
    }
    if out == 0 || !cpu.bus.guest_probe(out, 4, true) {
        return Some(E_POINTER);
    }
    let at = new_descriptor_ex(cpu, vt as u16, dims);
    if at == 0 {
        return Some(E_OUTOFMEMORY);
    }
    com::write_out(cpu, out, at);
    Some(S_OK)
}

/// SafeArrayCreateEx(vt, dims, bounds, extra): SafeArrayCreate's array,
/// whose interfaces' IID is the one at `extra` when it isn't NULL; for
/// VT_RECORD, `extra` is the records' IRecordInfo, which the array keeps
/// a reference to and asks for their size (what GetSize leaves in the
/// size, even if it fails). NULL without bounds, or without an
/// IRecordInfo for records.
pub fn safe_array_create_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[vt, dims, bounds, extra] = args else {
        unreachable!()
    };
    let vt = vt as u16;
    if bounds == 0 || !dims_ok(dims) || !cpu.bus.guest_probe(bounds, 8 * dims as usize, false) {
        return Some(0);
    }
    let list: Vec<(u32, i32)> = (0..dims)
        .rev()
        .map(|i| {
            let b = bounds + 8 * i;
            (
                cpu.bus.guest_read_32(b),
                cpu.bus.guest_read_32(b + 4) as i32,
            )
        })
        .collect();
    if vt == VT_RECORD {
        if extra == 0 {
            return Some(0);
        }
        let at = new_descriptor_ex(cpu, VT_RECORD, dims);
        if at == 0 {
            return Some(0);
        }
        write_bounds(cpu, at, &list);
        cpu.bus.guest_write_32(at - 4, extra);
        let vars = vec![super::CREATE_RECORDS, at, extra];
        return crate::win32::task::start(cpu, crate::win32::task::OLEAUT32_OBJECTS, vars, 0);
    }
    let Some(a) = create(cpu, vt, 0, &list) else {
        return Some(0);
    };
    let features = cpu.bus.guest_read_16(a.at + FEATURES);
    if features & FADF_HAVEIID != 0 && extra != 0 && cpu.bus.guest_probe(extra, 16, false) {
        let mut iid = [0u8; 16];
        cpu.bus.guest_read_bytes(extra, &mut iid);
        cpu.bus.guest_write_bytes(a.at - PREFIX, &iid);
    }
    Some(a.at)
}

/// SafeArrayCreateEx's task for an array of records (variables: the
/// kind, the descriptor, the IRecordInfo): GetSize into the descriptor's
/// element size, the data, then AddRef, in Windows 98 SE's order. Returns
/// the array, or NULL when memory is out.
pub fn create_records_step(
    cpu: &mut Cpu,
    t: &mut crate::win32::task::Task,
) -> crate::win32::task::Next {
    use crate::win32::task::Next;
    let (at, record) = (t.var(1), t.var(2));
    let method = |cpu: &mut Cpu, i| crate::win32::ole32::method(cpu, record, i);
    match t.step {
        0 => match method(cpu, GET_SIZE) {
            Some(m) => Next::call(m, &[record, at + ELEMENT], 1),
            None => Next::Done(0),
        },
        1 => {
            // What GetSize returned doesn't matter: the size is what it
            // left there.
            if !alloc_data(cpu, at) {
                free_descriptor(cpu, at);
                return Next::Done(0);
            }
            match method(cpu, 1) {
                Some(m) => Next::call(m, &[record], 2),
                None => Next::Done(at),
            }
        }
        _ => Next::Done(at),
    }
}

/// SafeArrayCopyData(source, target): the elements of `source` copied
/// over those of `target`, which are let go of first. The two must have
/// the same dimensions, counts and element size, else E_INVALIDARG.
pub fn safe_array_copy_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[from, to] = args else { unreachable!() };
    let (Some(a), Some(b)) = (describe(cpu, from), describe(cpu, to)) else {
        return Some(E_INVALIDARG);
    };
    // The types aren't compared: `describe` guesses that of a descriptor
    // without one from its element size.
    let counts = |x: &Array| x.bounds.iter().map(|&(n, _)| n).collect::<Vec<_>>();
    if a.element != b.element || counts(&a) != counts(&b) {
        return Some(E_INVALIDARG);
    }
    if a.data == 0 || b.data == 0 {
        return Some(E_INVALIDARG);
    }
    // The target's records get no RecordClear: their RecordCopy clears
    // them, and Windows 98 SE makes RecordCopy alone.
    let mut releases = Vec::new();
    if b.kind != VT_RECORD {
        for i in 0..b.count() {
            clear_element(cpu, b.ty(), b.data + i * b.element, &mut releases);
        }
    }
    let mut calls = Vec::new();
    for i in 0..a.count() {
        let (t, f) = (b.data + i * a.element, a.data + i * a.element);
        copy_element(cpu, a.ty(), t, f, &mut calls);
    }
    calls.extend(releases);
    run(cpu, S_OK, calls)
}

/// The features of the array at `at`, if it has a descriptor there.
fn features(cpu: &mut Cpu, at: u32) -> Option<u16> {
    describe(cpu, at).map(|_| cpu.bus.guest_read_16(at + FEATURES))
}

/// SafeArrayGetIID(array, out): the IID of an array that has one
/// (FADF_HAVEIID), else E_INVALIDARG.
pub fn safe_array_get_iid(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, out] = args else { unreachable!() };
    if features(cpu, at).is_none_or(|f| f & FADF_HAVEIID == 0)
        || !cpu.bus.guest_probe(out, 16, true)
    {
        return Some(E_INVALIDARG);
    }
    let mut iid = [0u8; 16];
    cpu.bus.guest_read_bytes(at - PREFIX, &mut iid);
    cpu.bus.guest_write_bytes(out, &iid);
    Some(S_OK)
}

/// SafeArraySetIID(array, iid): the IID of an array that has one
/// (FADF_HAVEIID), else E_INVALIDARG.
pub fn safe_array_set_iid(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, iid] = args else { unreachable!() };
    if features(cpu, at).is_none_or(|f| f & FADF_HAVEIID == 0)
        || !cpu.bus.guest_probe(iid, 16, false)
    {
        return Some(E_INVALIDARG);
    }
    let mut b = [0u8; 16];
    cpu.bus.guest_read_bytes(iid, &mut b);
    cpu.bus.guest_write_bytes(at - PREFIX, &b);
    Some(S_OK)
}

/// SafeArrayGetRecordInfo(array, out): the IRecordInfo of an array of
/// records, with a reference added, else E_INVALIDARG.
pub fn safe_array_get_record_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, out] = args else { unreachable!() };
    if features(cpu, at).is_none_or(|f| f & FADF_RECORD == 0) || !cpu.bus.guest_probe(out, 4, true)
    {
        return Some(E_INVALIDARG);
    }
    let record = cpu.bus.guest_read_32(at - 4);
    com::write_out(cpu, out, record);
    let mut calls = Vec::new();
    if let Some(m) = crate::win32::ole32::method(cpu, record, 1) {
        calls.push(vec![m, record]);
    }
    run(cpu, S_OK, calls)
}

/// SafeArraySetRecordInfo(array, record): the IRecordInfo of an array of
/// records, with a reference added to the new one and the old one's let
/// go of, else E_INVALIDARG.
pub fn safe_array_set_record_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[at, record] = args else { unreachable!() };
    if features(cpu, at).is_none_or(|f| f & FADF_RECORD == 0) {
        return Some(E_INVALIDARG);
    }
    let old = cpu.bus.guest_read_32(at - 4);
    cpu.bus.guest_write_32(at - 4, record);
    // Windows 98 SE releases the old one first. The array's own one
    // given again gets its AddRef first, so that a Release of the last
    // reference doesn't free it while the array keeps it.
    let release = crate::win32::ole32::method(cpu, old, 2).map(|m| vec![m, old]);
    let add_ref = crate::win32::ole32::method(cpu, record, 1).map(|m| vec![m, record]);
    let calls = if old == record {
        add_ref.into_iter().chain(release).collect()
    } else {
        release.into_iter().chain(add_ref).collect()
    };
    run(cpu, S_OK, calls)
}

/// VariantChangeType where an array is the value or the type: a
/// one-dimensional array of VT_UI1 to a BSTR of its bytes and a BSTR to
/// such an array, as BstrFromVector and VectorFromBstr make them, and
/// an array of VT_UI1 to a copy of itself. Every other change of an
/// array is DISP_E_TYPEMISMATCH, an array of VT_I4 to its own type too,
/// and leaves `dest` as it was: so Windows 98 SE does
/// (fixtures/probe-safearray-records, and Wine's safearray.c in
/// fixtures/probe-safearray-win98).
pub fn change_array(cpu: &mut Cpu, dest: u32, src: u32, vt: u16) -> Option<u32> {
    let mut at = src;
    let mut given = cpu.bus.guest_read_16(src);
    // A VARIANT that a VT_BYREF|VT_VARIANT points to stands for it.
    if given == VT_BYREF | VT_VARIANT {
        at = cpu.bus.guest_read_32(src + 8);
        if !cpu.bus.guest_probe(at, 16, false) {
            return Some(E_INVALIDARG);
        }
        given = cpu.bus.guest_read_16(at);
    }
    if given & !VT_BYREF == VT_ARRAY | VT_UI1 && vt == VT_ARRAY | VT_UI1 {
        if dest == at && given & VT_BYREF == 0 {
            return Some(S_OK);
        }
        return variant_copy_ind(cpu, &[dest, at]);
    }
    let mut p = cpu.bus.guest_read_32(at + 8);
    if given & VT_BYREF != 0 {
        if !cpu.bus.guest_probe(p, 4, false) {
            return Some(E_INVALIDARG);
        }
        p = cpu.bus.guest_read_32(p);
    }
    let (out_vt, value) = if given & !VT_BYREF == VT_ARRAY | VT_UI1 && vt == VT_BSTR {
        let Some(a) = describe(cpu, p) else {
            return Some(E_INVALIDARG);
        };
        // The VARIANT's type is what counts, not the descriptor's.
        if a.bounds.len() != 1 {
            return Some(super::variant::DISP_E_TYPEMISMATCH);
        }
        // An array with no data makes an empty BSTR.
        let mut bytes = vec![0u8; (a.elements() as u64 * a.element as u64) as usize];
        cpu.bus.guest_read_bytes(a.data, &mut bytes);
        let s = super::bstr_of_bytes(cpu, &bytes);
        if s == 0 {
            return Some(E_OUTOFMEMORY);
        }
        (VT_BSTR, s)
    } else if given & !VT_BYREF == VT_BSTR && vt == VT_ARRAY | VT_UI1 {
        let n = if p == 0 {
            0
        } else {
            cpu.bus.guest_read_32(p - 4)
        };
        let Some(b) = create(cpu, VT_UI1, 1, &[(n, 0)]) else {
            return Some(E_OUTOFMEMORY);
        };
        let mut bytes = vec![0u8; n as usize];
        cpu.bus.guest_read_bytes(p, &mut bytes);
        cpu.bus.guest_write_bytes(b.data, &bytes);
        (vt, b.at)
    } else {
        return Some(super::variant::DISP_E_TYPEMISMATCH);
    };
    // What `dest` held goes, the source too when it is `dest`.
    let mut calls = Vec::new();
    clear_variant(cpu, dest, &mut calls);
    cpu.bus.guest_fill(dest, 16, 0);
    cpu.bus.guest_write_16(dest, out_vt);
    cpu.bus.guest_write_32(dest + 8, value);
    run(cpu, S_OK, calls)
}

/// The value of the type `base` that `p` points to, as a VARIANT of its
/// own.
pub fn deref(cpu: &mut Cpu, base: u16, p: u32) -> Result<[u8; 16], u32> {
    let mut value = [0u8; 16];
    if base == VT_VARIANT || base == VT_DECIMAL {
        if !cpu.bus.guest_probe(p, 16, false) {
            return Err(E_INVALIDARG);
        }
        cpu.bus.guest_read_bytes(p, &mut value);
        // A DECIMAL fills the VARIANT but for the type, over its
        // reserved word.
        if base == VT_DECIMAL {
            value[..2].copy_from_slice(&base.to_le_bytes());
        }
    } else {
        let size = if base & VT_ARRAY != 0 {
            4
        } else {
            element_size(base).ok_or(super::variant::DISP_E_BADVARTYPE)? as usize
        };
        if !cpu.bus.guest_probe(p, size, false) {
            return Err(E_INVALIDARG);
        }
        cpu.bus.guest_read_bytes(p, &mut value[8..8 + size]);
        value[..2].copy_from_slice(&base.to_le_bytes());
    }
    Ok(value)
}

/// VariantCopyInd(dest, src): a copy of the value a VT_BYREF VARIANT
/// points to, or VariantCopy's of any other.
pub fn variant_copy_ind(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[dest, src] = args else { unreachable!() };
    if !cpu.bus.guest_probe(dest, 16, true) || !cpu.bus.guest_probe(src, 16, false) {
        return Some(E_INVALIDARG);
    }
    let vt = cpu.bus.guest_read_16(src);
    if vt & VT_BYREF == 0 {
        return super::variant::variant_copy(cpu, args);
    }
    // A reference to no type that it can copy is E_INVALIDARG, and only
    // then is the destination's type looked at, as VariantClear would
    // (Wine's vartest.c, fixtures/probe-vartest-win98). OLEAUT32 2.40
    // has no VT_I8 or VT_UI8.
    let (base, extra) = (vt & 0xFFF, vt & 0xF000);
    let no_copy = base <= 1
        || base == 15
        || base >= VT_VOID && base != VT_RECORD
        || matches!(base, VT_I8 | VT_UI8)
        || extra & (VT_VECTOR | VT_RESERVED) != 0;
    if extra & VT_ARRAY == 0 && no_copy {
        return Some(E_INVALIDARG);
    }
    if dest != src && !super::variant::valid_type(cpu.bus.guest_read_16(dest)) {
        return Some(super::variant::DISP_E_BADVARTYPE);
    }
    let p = cpu.bus.guest_read_32(src + 8);
    if vt == VT_BYREF | VT_RECORD {
        // A VT_BYREF record has its IRecordInfo beside the pointer, as
        // a VT_RECORD one has, and its copy is a VT_RECORD.
        let info = cpu.bus.guest_read_32(src + 12);
        if p != 0 && info == 0 {
            return Some(E_INVALIDARG);
        }
        return copy_record(cpu, dest, p, info);
    }
    let mut value = match deref(cpu, vt & !VT_BYREF, p) {
        Ok(v) => v,
        Err(e) => return Some(e),
    };
    // A VARIANT that a VT_BYREF|VT_VARIANT points to is dereferenced in
    // turn where it is VT_BYREF itself, unless it points to yet another
    // VARIANT, which is E_INVALIDARG: so Windows 98 SE copies them
    // (Wine's vartest.c, fixtures/probe-vartest-win98).
    let inner = u16::from_le_bytes([value[0], value[1]]);
    if vt == VT_BYREF | VT_VARIANT && inner & VT_BYREF != 0 && inner != VT_BYREF | VT_RECORD {
        if inner == VT_BYREF | VT_VARIANT {
            return Some(E_INVALIDARG);
        }
        let q = u32::from_le_bytes(value[8..12].try_into().unwrap());
        value = match deref(cpu, inner & !VT_BYREF, q) {
            Ok(v) => v,
            Err(e) => return Some(e),
        };
    }
    if u16::from_le_bytes([value[0], value[1]]) == VT_RECORD {
        // A VARIANT of a record that a VT_BYREF|VT_VARIANT points to is
        // copied as VariantCopy copies it.
        let word = |i: usize| u32::from_le_bytes(value[i..i + 4].try_into().unwrap());
        let (record, info) = (word(8), word(12));
        if record != 0 && info == 0 {
            return Some(E_INVALIDARG);
        }
        return copy_record(cpu, dest, record, info);
    }
    let scratch = crate::win32::ole32::task_alloc(cpu, 16);
    if scratch == 0 {
        return Some(E_OUTOFMEMORY);
    }
    cpu.bus.guest_write_bytes(scratch, &value);
    let mut releases = Vec::new();
    let mut calls = Vec::new();
    if dest != src {
        clear_variant(cpu, dest, &mut releases);
    }
    let ok = copy_variant(cpu, dest, scratch, &mut calls);
    crate::win32::ole32::task_free(cpu, scratch);
    calls.extend(releases);
    run(cpu, if ok { S_OK } else { E_OUTOFMEMORY }, calls)
}
