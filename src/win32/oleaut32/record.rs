//! IRecordInfo: GetRecordInfoFromTypeInfo's and GetRecordInfoFromGuids'
//! object, which describes a record type (TKIND_RECORD) of a type
//! library and makes, copies and clears records of it. SAFEARRAYs of
//! records (safearray.rs) call it for each element, and so does Visual
//! Basic 6's runtime for its user-defined types.
//!
//! A record's fields are as the library lays them out: what a field
//! holds is let go of by RecordClear (a BSTR freed, an interface or a
//! pointer to one released, a VARIANT cleared, a SAFEARRAY destroyed, a
//! record inside it cleared in turn, a C array element by element) and
//! copied by RecordCopy, which clears the target first; other fields
//! are copied byte for byte. GetField and PutField take a field by its
//! name as a VARIANT of its type.
//!
//! The object keeps its ITypeInfo, with a reference, as the id of its
//! interface, and its count of references in the interface's block: it
//! has no state of its own to save.
//!
//! What the methods do was checked against Windows 98 SE's OLEAUT32
//! 2.40 by the probe in fixtures/probe-safearray-records, whose results
//! are there. Their shape follows Wine's oleaut32/recinfo.c (LGPL 2.1
//! or later):
//!
//! Copyright 2005 Jacek Caban

use super::safearray::{self, Calls};
use super::typelib::{self, FieldKind, Layout};
use super::{dll_index, vtable};
use crate::cpu::Cpu;
use crate::win32::com::{self, E_INVALIDARG, E_NOINTERFACE, E_OUTOFMEMORY, Guid, S_OK};

pub const IID_IRECORDINFO: Guid = Guid::new(0x0000_002F, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

const DISP_E_BADVARTYPE: u32 = 0x8002_0008;
const TYPE_E_FIELDNOTFOUND: u32 = 0x8002_8017;
/// PutField's flag for a value to put in place of the field's, and the
/// other kinds of invoking, none of which it takes with it.
const INVOKE_PROPERTYPUT: u32 = 4;
const INVOKE_KINDS: u32 = 0xF;

const VT_BYREF: u16 = 0x4000;
const VT_ARRAY: u16 = 0x2000;
const VT_RECORD: u16 = 36;
const VT_CARRAY: u16 = 28;
const VT_VARIANT: u16 = 12;
const VT_DECIMAL: u16 = 14;

/// The count of references, after com.rs's header.
const REFS: u32 = com::HEADER;

/// The ITypeInfo of the IRecordInfo `this`, if it is one of these.
fn info_of(cpu: &mut Cpu, this: u32) -> Option<u32> {
    let (v, info) = com::interface_of(cpu, dll_index(), this)?;
    (v == vtable("IRecordInfo")).then_some(info)
}

/// The record type of the IRecordInfo `this`.
fn layout(cpu: &mut Cpu, this: u32) -> Result<Layout, u32> {
    let info = info_of(cpu, this).ok_or(E_INVALIDARG)?;
    typelib::record_layout(cpu, info)
}

/// The size of the records of the IRecordInfo `this`, if it is a
/// built-in one.
pub(super) fn size_of(cpu: &mut Cpu, this: u32) -> Option<u32> {
    layout(cpu, this).ok().map(|l| l.size)
}

/// An IRecordInfo of the record type of the built-in ITypeInfo `info`,
/// at `out`: E_INVALIDARG for a type that isn't a record, or a record
/// with no GUID, as Windows 98 SE refuses them. While one made of
/// `info` lives, it is that one again, with a reference added.
fn create(cpu: &mut Cpu, info: u32, out: u32) -> u32 {
    match typelib::record_layout(cpu, info) {
        Ok(l) if l.guid != com::GUID_NULL => {}
        _ => {
            com::write_out(cpu, out, 0);
            return E_INVALIDARG;
        }
    }
    let slot = info + typelib::RECORD_INFO_SLOT;
    let kept = cpu.bus.guest_read_32(slot);
    if info_of(cpu, kept) == Some(info) && cpu.bus.guest_read_32(kept + REFS) != 0 {
        add_ref(cpu, &[kept]);
        com::write_out(cpu, out, kept);
        return S_OK;
    }
    let Some(this) = com::new_interface(cpu, dll_index(), vtable("IRecordInfo"), info, 4) else {
        com::write_out(cpu, out, 0);
        return E_OUTOFMEMORY;
    };
    cpu.bus.guest_write_32(this + REFS, 1);
    typelib::info_add_ref(cpu, &[info]);
    cpu.bus.guest_write_32(slot, this);
    com::write_out(cpu, out, this);
    S_OK
}

/// GetRecordInfoFromTypeInfo(info, out): an IRecordInfo of the record
/// type `info` describes. E_INVALIDARG for any other type, or an
/// ITypeInfo that isn't OLEAUT32's.
pub fn get_record_info_from_type_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[info, out] = args else { unreachable!() };
    if info == 0 || out == 0 || typelib::info_of(cpu, info).is_none() {
        return Some(E_INVALIDARG);
    }
    Some(create(cpu, info, out))
}

/// GetRecordInfoFromGuids(lib, major, minor, lcid, guid, out): the
/// record type `guid` of the registered library `lib`, as
/// LoadRegTypeLib and GetTypeInfoOfGuid find it.
pub fn get_record_info_from_guids(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[lib_guid, major, minor, lcid, guid, out] = args else {
        unreachable!()
    };
    if out == 0 || guid == 0 {
        return Some(E_INVALIDARG);
    }
    com::write_out(cpu, out, 0);
    let scratch = crate::win32::ole32::task_alloc(cpu, 8);
    if scratch == 0 {
        return Some(E_OUTOFMEMORY);
    }
    let result = (|| {
        let hr = typelib::load_reg_type_lib(cpu, &[lib_guid, major, minor, lcid, scratch])
            .unwrap_or(E_INVALIDARG);
        if hr != S_OK {
            return hr;
        }
        let lib = cpu.bus.guest_read_32(scratch);
        let hr =
            typelib::get_type_info_of_guid(cpu, &[lib, guid, scratch + 4]).unwrap_or(E_INVALIDARG);
        typelib::lib_release(cpu, &[lib]);
        if hr != S_OK {
            return hr;
        }
        let info = cpu.bus.guest_read_32(scratch + 4);
        let hr = create(cpu, info, out);
        typelib::info_release(cpu, &[info]);
        hr
    })();
    crate::win32::ole32::task_free(cpu, scratch);
    Some(result)
}

pub fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    let (Some(_), Some(iid)) = (info_of(cpu, this), Guid::read(cpu, iid)) else {
        return Some(E_INVALIDARG);
    };
    if iid != com::IID_IUNKNOWN && iid != IID_IRECORDINFO {
        com::write_out(cpu, out, 0);
        return Some(E_NOINTERFACE);
    }
    add_ref(cpu, &[this]);
    com::write_out(cpu, out, this);
    Some(S_OK)
}

pub fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if info_of(cpu, this).is_none() {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + REFS).saturating_add(1);
    cpu.bus.guest_write_32(this + REFS, refs);
    Some(refs)
}

pub fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    let Some(info) = info_of(cpu, this) else {
        return Some(0);
    };
    let refs = cpu.bus.guest_read_32(this + REFS).saturating_sub(1);
    cpu.bus.guest_write_32(this + REFS, refs);
    if refs == 0 {
        let slot = info + typelib::RECORD_INFO_SLOT;
        if cpu.bus.guest_read_32(slot) == this {
            cpu.bus.guest_write_32(slot, 0);
        }
        typelib::info_release(cpu, &[info]);
        com::free_interface(cpu, this);
    }
    Some(refs)
}

/// What the fields of the record of `layout` at `at` hold, let go of:
/// the calls into the program it needs go into `calls`.
fn clear(cpu: &mut Cpu, layout: &Layout, at: u32, calls: &mut Calls) {
    for f in &layout.fields {
        clear_kind(cpu, &f.kind, f.vt, at + f.offset, calls);
    }
}

/// What a field of the kind `kind` and the VARTYPE `vt` at `p` holds,
/// let go of: a C array's elements one by one, as Windows 98 SE clears
/// the BSTRs of a C array of them.
fn clear_kind(cpu: &mut Cpu, kind: &FieldKind, vt: u16, p: u32, calls: &mut Calls) {
    match kind {
        FieldKind::Bytes(_) => {}
        FieldKind::Bstr => {
            let s = cpu.bus.guest_read_32(p);
            super::free_bstr(cpu, s);
            cpu.bus.guest_write_32(p, 0);
        }
        FieldKind::Iface => {
            let i = cpu.bus.guest_read_32(p);
            if let Some(m) = crate::win32::ole32::method(cpu, i, 2) {
                calls.push(vec![m, i]);
            }
            cpu.bus.guest_write_32(p, 0);
        }
        FieldKind::Variant => safearray::clear_variant(cpu, p, calls),
        FieldKind::Array => safearray::clear_value(cpu, vt, p, calls),
        FieldKind::Record(inner) => clear(cpu, inner, p, calls),
        FieldKind::CArray {
            elem,
            vt,
            count,
            size,
        } => {
            for i in 0..*count {
                clear_kind(cpu, elem, *vt, p + i * size, calls);
            }
        }
    }
}

/// The record of `layout` at `from` copied to `to`, which holds nothing:
/// the calls into the program it needs go into `calls`. False when
/// memory is out.
fn copy(cpu: &mut Cpu, layout: &Layout, from: u32, to: u32, calls: &mut Calls) -> bool {
    let mut bytes = vec![0u8; layout.size as usize];
    cpu.bus.guest_read_bytes(from, &mut bytes);
    cpu.bus.guest_write_bytes(to, &bytes);
    let mut ok = true;
    for f in &layout.fields {
        let (s, d) = (from + f.offset, to + f.offset);
        ok &= copy_kind(cpu, &f.kind, f.vt, s, d, calls);
    }
    ok
}

/// What a field of the kind `kind` and the VARTYPE `vt` at `s` holds,
/// copied to `d`, which has its bytes already: a C array's elements one
/// by one.
fn copy_kind(cpu: &mut Cpu, kind: &FieldKind, vt: u16, s: u32, d: u32, calls: &mut Calls) -> bool {
    match kind {
        FieldKind::Bytes(_) => true,
        FieldKind::Bstr => {
            let b = cpu.bus.guest_read_32(s);
            let c = super::copy_bstr(cpu, b);
            cpu.bus.guest_write_32(d, c);
            b == 0 || c != 0
        }
        FieldKind::Iface => {
            let i = cpu.bus.guest_read_32(s);
            if let Some(m) = crate::win32::ole32::method(cpu, i, 1) {
                calls.push(vec![m, i]);
            }
            true
        }
        FieldKind::Variant => safearray::copy_variant(cpu, d, s, calls),
        FieldKind::Array => safearray::copy_value(cpu, vt, d, s, calls),
        FieldKind::Record(inner) => copy(cpu, inner, s, d, calls),
        FieldKind::CArray {
            elem,
            vt,
            count,
            size,
        } => {
            let mut ok = true;
            for i in 0..*count {
                ok &= copy_kind(cpu, elem, *vt, s + i * size, d + i * size, calls);
            }
            ok
        }
    }
}

fn run(cpu: &mut Cpu, hr: u32, calls: Calls) -> Option<u32> {
    crate::win32::ole32::call_list(cpu, hr, &calls)
}

/// RecordInit(record): the record zeroed.
pub fn record_init(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, at] = args else { unreachable!() };
    let l = match layout(cpu, this) {
        Ok(l) => l,
        Err(e) => return Some(e),
    };
    if at == 0 || !cpu.bus.guest_probe(at, l.size as usize, true) {
        return Some(E_INVALIDARG);
    }
    cpu.bus.guest_fill(at, l.size as usize, 0);
    Some(S_OK)
}

/// RecordClear(record): what its fields hold let go of.
pub fn record_clear(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, at] = args else { unreachable!() };
    let l = match layout(cpu, this) {
        Ok(l) => l,
        Err(e) => return Some(e),
    };
    if at == 0 || !cpu.bus.guest_probe(at, l.size as usize, true) {
        return Some(E_INVALIDARG);
    }
    let mut calls = Vec::new();
    clear(cpu, &l, at, &mut calls);
    run(cpu, S_OK, calls)
}

/// RecordCopy(from, to): `to` cleared, then a copy of `from`.
pub fn record_copy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, from, to] = args else {
        unreachable!()
    };
    let l = match layout(cpu, this) {
        Ok(l) => l,
        Err(e) => return Some(e),
    };
    let n = l.size as usize;
    if from == 0
        || to == 0
        || !cpu.bus.guest_probe(from, n, false)
        || !cpu.bus.guest_probe(to, n, true)
    {
        return Some(E_INVALIDARG);
    }
    let mut releases = Vec::new();
    clear(cpu, &l, to, &mut releases);
    let mut calls = Vec::new();
    let ok = copy(cpu, &l, from, to, &mut calls);
    calls.extend(releases);
    run(cpu, if ok { S_OK } else { E_OUTOFMEMORY }, calls)
}

/// GetGuid(out).
pub fn get_guid(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, out] = args else { unreachable!() };
    let l = match layout(cpu, this) {
        Ok(l) => l,
        Err(e) => return Some(e),
    };
    if out == 0 || !cpu.bus.guest_probe(out, 16, true) {
        return Some(E_INVALIDARG);
    }
    cpu.bus.guest_write_bytes(out, &l.guid.0);
    Some(S_OK)
}

/// GetName(out): the type's name as a new BSTR.
pub fn get_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, out] = args else { unreachable!() };
    let l = match layout(cpu, this) {
        Ok(l) => l,
        Err(e) => return Some(e),
    };
    if out == 0 {
        return Some(E_INVALIDARG);
    }
    let name = super::new_bstr(cpu, &l.name);
    com::write_out(cpu, out, name);
    Some(if name == 0 { E_OUTOFMEMORY } else { S_OK })
}

/// GetSize(out): a record's size in bytes.
pub fn get_size(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, out] = args else { unreachable!() };
    let l = match layout(cpu, this) {
        Ok(l) => l,
        Err(e) => return Some(e),
    };
    if !com::write_out(cpu, out, l.size) {
        return Some(E_INVALIDARG);
    }
    Some(S_OK)
}

/// GetTypeInfo(out): the ITypeInfo, with a reference added.
pub fn get_type_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, out] = args else { unreachable!() };
    let Some(info) = info_of(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if !com::write_out(cpu, out, info) {
        return Some(E_INVALIDARG);
    }
    typelib::info_add_ref(cpu, &[info]);
    Some(S_OK)
}

/// The field named by the Unicode string `name` of the record type of
/// `this`, with its record type: the field's place, VARTYPE and kind.
fn field(cpu: &mut Cpu, this: u32, name: u32) -> Result<(u32, u16, FieldKind), u32> {
    let l = layout(cpu, this)?;
    let name = super::wide_string(cpu, name).ok_or(E_INVALIDARG)?;
    let f = l
        .fields
        .iter()
        .find(|f| f.name.eq_ignore_ascii_case(&name))
        .ok_or(TYPE_E_FIELDNOTFOUND)?;
    Ok((f.offset, f.vt, f.kind.clone()))
}

/// Whether a field of the type `vt` and the kind `kind` can be a
/// VARIANT's value.
/// Records and C arrays, which Windows 98 SE gives as VT_RECORD and
/// VT_ARRAY VARIANTs, aren't written here (#4028).
fn variant_field(vt: u16, kind: &FieldKind) -> bool {
    !matches!(kind, FieldKind::Record(_)) && vt < 0x40 && vt != VT_RECORD && vt != VT_CARRAY
        || matches!(kind, FieldKind::Array)
}

/// GetField(record, name, out): a copy of the field's value in the
/// VARIANT `out`, which is cleared first.
pub fn get_field(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, at, name, out] = args else {
        unreachable!()
    };
    let (offset, vt, kind) = match field(cpu, this, name) {
        Ok(f) => f,
        Err(e) => return Some(e),
    };
    if at == 0 || !cpu.bus.guest_probe(out, 16, true) {
        return Some(E_INVALIDARG);
    }
    if !variant_field(vt, &kind) {
        return Some(DISP_E_BADVARTYPE);
    }
    // The field as a VARIANT of its own, which VariantCopy copies.
    let value = match safearray::deref(cpu, vt, at + offset) {
        Ok(v) => v,
        Err(e) => return Some(e),
    };
    let scratch = crate::win32::ole32::task_alloc(cpu, 16);
    if scratch == 0 {
        return Some(E_OUTOFMEMORY);
    }
    cpu.bus.guest_write_bytes(scratch, &value);
    let mut releases = Vec::new();
    safearray::clear_variant(cpu, out, &mut releases);
    let mut calls = Vec::new();
    let ok = safearray::copy_variant(cpu, out, scratch, &mut calls);
    crate::win32::ole32::task_free(cpu, scratch);
    calls.extend(releases);
    run(cpu, if ok { S_OK } else { E_OUTOFMEMORY }, calls)
}

/// GetFieldNoCopy(record, name, out, data): the VARIANT `out` points to
/// the field (VT_BYREF). `data` is for a C array's data, and is NULL for
/// the other fields, as on Windows 98 SE.
pub fn get_field_no_copy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, at, name, out, data] = args else {
        unreachable!()
    };
    let (offset, vt, kind) = match field(cpu, this, name) {
        Ok(f) => f,
        Err(e) => return Some(e),
    };
    if at == 0 || data == 0 || !cpu.bus.guest_probe(out, 16, true) {
        return Some(E_INVALIDARG);
    }
    if !variant_field(vt, &kind) {
        return Some(DISP_E_BADVARTYPE);
    }
    let mut calls = Vec::new();
    safearray::clear_variant(cpu, out, &mut calls);
    cpu.bus.guest_fill(out, 16, 0);
    cpu.bus.guest_write_16(out, vt | VT_BYREF);
    cpu.bus.guest_write_32(out + 8, at + offset);
    com::write_out(cpu, data, 0);
    run(cpu, S_OK, calls)
}

/// PutField(flags, record, name, value) and PutFieldNoCopy: the field
/// takes the VARIANT's value changed to its type, what it held let go
/// of. INVOKE_PROPERTYPUT is the only kind of invoking taken, alone:
/// Windows 98 SE refuses it with INVOKE_PROPERTYPUTREF or INVOKE_FUNC.
/// PutField copies a BSTR, interface or array, PutFieldNoCopy takes them
/// as they are. An array field takes only an array of its own type.
fn put(cpu: &mut Cpu, args: &[u32], copy: bool) -> Option<u32> {
    let &[this, flags, at, name, value] = args else {
        unreachable!()
    };
    if flags & INVOKE_KINDS != INVOKE_PROPERTYPUT {
        return Some(E_INVALIDARG);
    }
    let (offset, vt, kind) = match field(cpu, this, name) {
        Ok(f) => f,
        Err(e) => return Some(e),
    };
    if at == 0 || !cpu.bus.guest_probe(value, 16, false) {
        return Some(E_INVALIDARG);
    }
    if !variant_field(vt, &kind) {
        return Some(DISP_E_BADVARTYPE);
    }
    let field = at + offset;
    let mut releases = Vec::new();
    if vt == VT_VARIANT {
        // VariantCopy's copy, or the VARIANT as it is.
        safearray::clear_variant(cpu, field, &mut releases);
        if !copy {
            let mut b = [0u8; 16];
            cpu.bus.guest_read_bytes(value, &mut b);
            cpu.bus.guest_write_bytes(field, &b);
            return run(cpu, S_OK, releases);
        }
        let mut calls = Vec::new();
        let ok = safearray::copy_variant(cpu, field, value, &mut calls);
        calls.extend(releases);
        return run(cpu, if ok { S_OK } else { E_OUTOFMEMORY }, calls);
    }
    let given = cpu.bus.guest_read_16(value);
    if !copy && given == vt {
        // PutFieldNoCopy takes the value as it is: the field owns it now.
        safearray::clear_value(cpu, vt, field, &mut releases);
        if vt == VT_DECIMAL {
            let mut b = [0u8; 16];
            cpu.bus.guest_read_bytes(value, &mut b);
            b[..2].fill(0);
            cpu.bus.guest_write_bytes(field, &b);
        } else {
            let mut b = vec![0u8; field_size(vt)];
            cpu.bus.guest_read_bytes(value + 8, &mut b);
            cpu.bus.guest_write_bytes(field, &b);
        }
        return run(cpu, S_OK, releases);
    }
    if vt & VT_ARRAY != 0 {
        // SafeArrayCopy's copy of an array of the field's own type, which
        // VariantChangeType doesn't make. It is made before the field's
        // array goes, as that may be the same array.
        if given & !VT_BYREF != vt {
            return Some(E_INVALIDARG);
        }
        let from = if given & VT_BYREF != 0 {
            cpu.bus.guest_read_32(value + 8)
        } else {
            value + 8
        };
        if !cpu.bus.guest_probe(from, 4, false) {
            return Some(E_INVALIDARG);
        }
        let old = cpu.bus.guest_read_32(field);
        let mut calls = Vec::new();
        if !safearray::copy_value(cpu, vt, field, from, &mut calls) {
            cpu.bus.guest_write_32(field, old);
            return run(cpu, E_OUTOFMEMORY, calls);
        }
        safearray::destroy(cpu, old, &mut calls);
        return run(cpu, S_OK, calls);
    }
    // VariantChangeType's value of the field's type, in a VARIANT of its
    // own, which the field then takes.
    let scratch = crate::win32::ole32::task_alloc(cpu, 16);
    if scratch == 0 {
        return Some(E_OUTOFMEMORY);
    }
    cpu.bus.guest_fill(scratch, 16, 0);
    let stored = super::variant::change_from(cpu, value, vt, 0)
        .and_then(|out| super::variant::store(cpu, scratch, out));
    let calls = match stored {
        Ok(calls) => calls,
        Err(e) => {
            crate::win32::ole32::task_free(cpu, scratch);
            return Some(e);
        }
    };
    safearray::clear_value(cpu, vt, field, &mut releases);
    if vt == VT_DECIMAL {
        let mut b = [0u8; 16];
        cpu.bus.guest_read_bytes(scratch, &mut b);
        b[..2].fill(0);
        cpu.bus.guest_write_bytes(field, &b);
    } else {
        let mut b = vec![0u8; field_size(vt)];
        cpu.bus.guest_read_bytes(scratch + 8, &mut b);
        cpu.bus.guest_write_bytes(field, &b);
    }
    crate::win32::ole32::task_free(cpu, scratch);
    let mut calls = calls;
    calls.extend(releases);
    run(cpu, S_OK, calls)
}

/// The bytes a field of the type `vt` takes in a record, as a VARIANT
/// holds its value; a DECIMAL fills the VARIANT but for its type.
fn field_size(vt: u16) -> usize {
    match vt {
        16 | 17 => 1,
        2 | 11 | 18 => 2,
        5 | 6 | 7 | 20 | 21 => 8,
        _ => 4,
    }
}

pub fn put_field(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put(cpu, args, true)
}

pub fn put_field_no_copy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put(cpu, args, false)
}

/// GetFieldNames(count, names): with `names` NULL, the count of fields;
/// else as many names as `count` says, as new BSTRs.
pub fn get_field_names(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, count, names] = args else {
        unreachable!()
    };
    let l = match layout(cpu, this) {
        Ok(l) => l,
        Err(e) => return Some(e),
    };
    if count == 0 || !cpu.bus.guest_probe(count, 4, true) {
        return Some(E_INVALIDARG);
    }
    let n = l.fields.len() as u32;
    if names == 0 {
        cpu.bus.guest_write_32(count, n);
        return Some(S_OK);
    }
    let want = cpu.bus.guest_read_32(count).min(n);
    if !cpu.bus.guest_probe(names, 4 * want as usize, true) {
        return Some(E_INVALIDARG);
    }
    for (i, f) in l.fields.iter().take(want as usize).enumerate() {
        let b = super::new_bstr(cpu, &f.name);
        cpu.bus.guest_write_32(names + 4 * i as u32, b);
    }
    cpu.bus.guest_write_32(count, want);
    Some(S_OK)
}

/// IsMatchingType(other): whether `other` describes the same type, by
/// its GUID.
pub fn is_matching_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, other] = args else { unreachable!() };
    let (Ok(a), Ok(b)) = (layout(cpu, this), layout(cpu, other)) else {
        return Some(0);
    };
    Some((a.guid == b.guid) as u32)
}

/// RecordCreate(): a new record, zeroed, in a block of the task
/// allocator; NULL when memory is out.
pub fn record_create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Ok(l) = layout(cpu, args[0]) else {
        return Some(0);
    };
    let at = crate::win32::ole32::task_alloc(cpu, l.size);
    if at != 0 {
        cpu.bus.guest_fill(at, l.size as usize, 0);
    }
    Some(at)
}

/// RecordCreateCopy(from, out): a new record, a copy of `from`.
pub fn record_create_copy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, from, out] = args else {
        unreachable!()
    };
    let l = match layout(cpu, this) {
        Ok(l) => l,
        Err(e) => return Some(e),
    };
    if from == 0 || out == 0 || !cpu.bus.guest_probe(from, l.size as usize, false) {
        return Some(E_INVALIDARG);
    }
    let at = crate::win32::ole32::task_alloc(cpu, l.size);
    if at == 0 {
        com::write_out(cpu, out, 0);
        return Some(E_OUTOFMEMORY);
    }
    cpu.bus.guest_fill(at, l.size as usize, 0);
    let mut calls = Vec::new();
    let ok = copy(cpu, &l, from, at, &mut calls);
    com::write_out(cpu, out, at);
    run(cpu, if ok { S_OK } else { E_OUTOFMEMORY }, calls)
}

/// RecordDestroy(record): the record cleared and its block freed, after
/// the calls its fields need.
pub fn record_destroy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, at] = args else { unreachable!() };
    let l = match layout(cpu, this) {
        Ok(l) => l,
        Err(e) => return Some(e),
    };
    // Windows 98 SE refuses NULL (fixtures/probe-safearray-records).
    if at == 0 {
        return Some(E_INVALIDARG);
    }
    let mut calls = Vec::new();
    clear(cpu, &l, at, &mut calls);
    calls.push(crate::win32::ole32::task_free_call(cpu, at));
    run(cpu, S_OK, calls)
}
