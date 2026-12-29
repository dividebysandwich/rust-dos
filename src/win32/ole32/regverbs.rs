//! What the registry says of an OLE object's class: OleRegGetUserType,
//! its names for the user, and OleRegEnumVerbs, what can be done with
//! it. ATL's controls answer IOleObject::GetUserType and EnumVerbs with
//! them.
//!
//! The results are as Windows 98 SE gives them
//! (`fixtures/probe-ole-data`).

use super::compobj::strtol;
use super::{dll_index, task_alloc, task_free, vtable};
use crate::cpu::Cpu;
use crate::win32::com::{
    self, E_INVALIDARG, E_NOINTERFACE, E_OUTOFMEMORY, E_POINTER, Guid, IID_IUNKNOWN, S_FALSE, S_OK,
};
use crate::win32::kernel32;
use crate::win32::registry::{self, HKEY_CLASSES_ROOT};

const IID_IENUMOLEVERB: Guid = Guid::new(0x104, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

/// OleRegGetUserType's answer for a class without a name.
const REGDB_E_INVALIDVALUE: u32 = 0x8004_0153;
const REGDB_E_CLASSNOTREG: u32 = 0x8004_0154;
const OLEOBJ_E_NOVERBS: u32 = 0x8004_0180;

/// USERCLASSTYPE_FULL, and USERCLASSTYPE_SHORT and USERCLASSTYPE_APPNAME,
/// which AuxUserType has keys for.
const FULL: u32 = 1;
const SHORT: u32 = 2;
const APPNAME: u32 = 3;

/// A verb whose registry value has no attributes:
/// OLEVERBATTRIB_ONCONTAINERMENU.
const ON_CONTAINER_MENU: u32 = 2;

/// Where an enumerator's fields are, from its interface: its references,
/// how many verbs it has and its place among them. The verbs come after,
/// as OLEVERBs whose names are offsets from the interface.
const REFS: u32 = com::HEADER;
const COUNT: u32 = com::HEADER + 4;
const AT: u32 = com::HEADER + 8;
const VERBS: u32 = com::HEADER + 12;

/// An OLEVERB: the verb, its name, its menu flags and its attributes.
const OLEVERB: u32 = 16;
const NAME: u32 = 4;

/// The class at `clsid` as its key's path, or the error for a null
/// pointer or a class that isn't registered.
fn class_key(cpu: &mut Cpu, clsid: u32) -> Result<String, u32> {
    let clsid = Guid::read(cpu, clsid).ok_or(E_INVALIDARG)?;
    registered_class_key(cpu, clsid)
}

fn registered_class_key(cpu: &mut Cpu, clsid: Guid) -> Result<String, u32> {
    let class = format!("CLSID\\{clsid}");
    if registry::key_exists(cpu, HKEY_CLASSES_ROOT, &class) {
        Ok(class)
    } else {
        Err(REGDB_E_CLASSNOTREG)
    }
}

/// A string of the registry's in UTF-16. Each of its chars is a byte of
/// the ANSI code page.
fn wide(cpu: &Cpu, text: &str) -> Vec<u16> {
    kernel32::ansi_to_wide(cpu, &crate::dosstr::to_bytes(text))
}

/// `text` in UTF-16 with its 0, in a block of the task allocator, or 0.
pub(super) fn wide_block(cpu: &mut Cpu, text: &[u16]) -> u32 {
    let at = task_alloc(cpu, 2 * (text.len() as u32 + 1));
    if at != 0 {
        write_units(cpu, at, text);
    }
    at
}

fn write_units(cpu: &mut Cpu, at: u32, text: &[u16]) {
    let bytes: Vec<u8> = text
        .iter()
        .chain(&[0])
        .flat_map(|c| c.to_le_bytes())
        .collect();
    cpu.bus.guest_write_bytes(at, &bytes);
}

/// OleRegGetUserType(clsid, form, out): the class's short name (2) or its
/// application's (3) from its AuxUserType key, and the class's own name
/// for any other form and where the key has none. A class without a name
/// of its own gives REGDB_E_INVALIDVALUE for the full name (1), and for
/// every form if it hasn't the AuxUserType key either, else "".
pub fn ole_reg_get_user_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[clsid, form, out] = args else {
        unreachable!()
    };
    if !com::write_out(cpu, out, 0) {
        return Some(E_INVALIDARG);
    }
    let Some(clsid) = Guid::read(cpu, clsid) else {
        return Some(E_INVALIDARG);
    };
    let name = match user_type_name(cpu, clsid, form) {
        Ok(name) => name,
        Err(hr) => return Some(hr),
    };
    let units = wide(cpu, &name);
    let at = wide_block(cpu, &units);
    if at == 0 {
        return Some(E_OUTOFMEMORY);
    }
    com::write_out(cpu, out, at);
    Some(S_OK)
}

/// The registered class name, before encoding it for the caller.
pub(crate) fn user_type_name(cpu: &mut Cpu, clsid: Guid, form: u32) -> Result<String, u32> {
    let class = registered_class_key(cpu, clsid)?;
    let own = if matches!(form, SHORT | APPNAME) {
        let key = format!("{class}\\AuxUserType\\{form}");
        registry::string_value(cpu, HKEY_CLASSES_ROOT, &key, "").filter(|n| !n.is_empty())
    } else {
        None
    };
    let name = own
        .or_else(|| registry::string_value(cpu, HKEY_CLASSES_ROOT, &class, ""))
        .unwrap_or_default();
    if name.is_empty() {
        let aux = format!("{class}\\AuxUserType");
        if form == FULL || !registry::key_exists(cpu, HKEY_CLASSES_ROOT, &aux) {
            return Err(REGDB_E_INVALIDVALUE);
        }
    }
    Ok(name)
}

/// A verb's registry value, "name,menu flags,attributes": the numbers
/// are what C's strtol reads, 0 for no flags.
fn parse(value: &str) -> (&str, u32, u32) {
    let mut parts = value.split(',');
    let name = parts.next().unwrap_or_default();
    let flags = parts.next().map_or(0, |p| strtol(p) as u32);
    let attributes = parts.next().map_or(ON_CONTAINER_MENU, |p| strtol(p) as u32);
    (name, flags, attributes)
}

/// OleRegEnumVerbs(clsid, out): an enumerator of the verbs under the
/// class's Verb key, in the order of their numbers, one without a value
/// having an empty name. A new one has two
/// references on Windows 98 SE, and its clones one.
pub fn ole_reg_enum_verbs(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[clsid, out] = args else { unreachable!() };
    if !com::write_out(cpu, out, 0) {
        return Some(E_INVALIDARG);
    }
    let class = match class_key(cpu, clsid) {
        Ok(class) => class,
        Err(hr) => return Some(hr),
    };
    let key = format!("{class}\\Verb");
    let found = registry::subkey_strings(cpu, HKEY_CLASSES_ROOT, &key, "");
    if found.is_empty() {
        return Some(OLEOBJ_E_NOVERBS);
    }
    let mut verbs: Vec<(i32, &str)> = found
        .iter()
        .map(|(number, value)| (strtol(number), value.as_deref().unwrap_or_default()))
        .collect();
    verbs.sort_by_key(|v| v.0);
    // The OLEVERBs, and the names after them.
    let mut entries = Vec::new();
    let mut names = Vec::new();
    let names_at = VERBS + OLEVERB * verbs.len() as u32;
    for &(verb, value) in &verbs {
        let (name, flags, attributes) = parse(value);
        let offset = names_at + 2 * names.len() as u32;
        for field in [verb as u32, offset, flags, attributes] {
            entries.extend_from_slice(&field.to_le_bytes());
        }
        names.extend(wide(cpu, name));
        names.push(0);
    }
    entries.extend(names.iter().flat_map(|c| c.to_le_bytes()));
    let extra = VERBS - com::HEADER + entries.len() as u32;
    let Some(new) = com::new_interface(cpu, dll_index(), vtable("IEnumOLEVERB"), 0, extra) else {
        return Some(E_OUTOFMEMORY);
    };
    cpu.bus.guest_write_32(new + REFS, 2);
    cpu.bus.guest_write_32(new + COUNT, verbs.len() as u32);
    cpu.bus.guest_write_bytes(new + VERBS, &entries);
    com::write_out(cpu, out, new);
    Some(S_OK)
}

fn is_enumerator(cpu: &mut Cpu, this: u32) -> bool {
    com::interface_of(cpu, dll_index(), this).is_some_and(|(v, _)| v == vtable("IEnumOLEVERB"))
}

pub fn enum_query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, iid, out] = args else {
        unreachable!()
    };
    if out == 0 {
        return Some(E_POINTER);
    }
    com::write_out(cpu, out, 0);
    let Some(iid) = Guid::read(cpu, iid) else {
        return Some(E_INVALIDARG);
    };
    if !is_enumerator(cpu, this) || iid != IID_IUNKNOWN && iid != IID_IENUMOLEVERB {
        return Some(E_NOINTERFACE);
    }
    enum_add_ref(cpu, &[this]);
    com::write_out(cpu, out, this);
    Some(S_OK)
}

pub fn enum_add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if !is_enumerator(cpu, this) {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + REFS).saturating_add(1);
    cpu.bus.guest_write_32(this + REFS, refs);
    Some(refs)
}

pub fn enum_release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    if !is_enumerator(cpu, this) {
        return Some(0);
    }
    let refs = cpu.bus.guest_read_32(this + REFS).saturating_sub(1);
    cpu.bus.guest_write_32(this + REFS, refs);
    if refs == 0 {
        com::free_interface(cpu, this);
    }
    Some(refs)
}

/// How many verbs the enumerator has, and its place among them.
fn place(cpu: &mut Cpu, this: u32) -> (u32, u32) {
    let count = cpu.bus.guest_read_32(this + COUNT);
    let at = cpu.bus.guest_read_32(this + AT);
    (count, at.min(count))
}

/// IEnumOLEVERB::Next(this, count, out, fetched): OLEVERBs, each with a
/// name for the caller to free; S_FALSE when fewer than `count` are left.
/// Without `fetched` it gives one.
pub fn enum_next(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, wanted, out, fetched] = args else {
        unreachable!()
    };
    if fetched != 0 {
        com::write_out(cpu, fetched, 0);
    }
    if !is_enumerator(cpu, this) || out == 0 || (wanted != 1 && fetched == 0) {
        return Some(E_INVALIDARG);
    }
    let (count, at) = place(cpu, this);
    let given = wanted.min(count - at);
    let space = (OLEVERB * given) as usize;
    if !cpu.bus.guest_probe(out, space, true) {
        return Some(E_INVALIDARG);
    }
    for i in 0..given {
        let (from, to) = (this + VERBS + OLEVERB * (at + i), out + OLEVERB * i);
        let mut verb = [0; OLEVERB as usize];
        cpu.bus.guest_read_bytes(from, &mut verb);
        let text = this + cpu.bus.guest_read_32(from + NAME);
        let units = super::moniker::units_at(cpu, text).unwrap_or_default();
        let name = wide_block(cpu, &units);
        if name == 0 {
            for k in 0..i {
                let name = cpu.bus.guest_read_32(out + OLEVERB * k + NAME);
                task_free(cpu, name);
            }
            return Some(E_OUTOFMEMORY);
        }
        cpu.bus.guest_write_bytes(to, &verb);
        cpu.bus.guest_write_32(to + NAME, name);
    }
    cpu.bus.guest_write_32(this + AT, at + given);
    if fetched != 0 {
        com::write_out(cpu, fetched, given);
    }
    Some(if given == wanted { S_OK } else { S_FALSE })
}

/// IEnumOLEVERB::Skip(this, count).
pub fn enum_skip(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, skipped] = args else {
        unreachable!()
    };
    if !is_enumerator(cpu, this) {
        return Some(E_INVALIDARG);
    }
    let (count, at) = place(cpu, this);
    let given = skipped.min(count - at);
    cpu.bus.guest_write_32(this + AT, at + given);
    Some(if given == skipped { S_OK } else { S_FALSE })
}

/// IEnumOLEVERB::Reset(this).
pub fn enum_reset(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !is_enumerator(cpu, args[0]) {
        return Some(E_INVALIDARG);
    }
    cpu.bus.guest_write_32(args[0] + AT, 0);
    Some(S_OK)
}

/// IEnumOLEVERB::Clone(this, out): another enumerator at the same place.
pub fn enum_clone(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[this, out] = args else { unreachable!() };
    if !is_enumerator(cpu, this) || !com::write_out(cpu, out, 0) {
        return Some(E_INVALIDARG);
    }
    let Some(size) = super::task_size(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let extra = size - com::HEADER;
    let Some(new) = com::new_interface(cpu, dll_index(), vtable("IEnumOLEVERB"), 0, extra) else {
        return Some(E_OUTOFMEMORY);
    };
    let mut fields = vec![0; extra as usize];
    cpu.bus.guest_read_bytes(this + com::HEADER, &mut fields);
    cpu.bus.guest_write_bytes(new + com::HEADER, &fields);
    cpu.bus.guest_write_32(new + REFS, 1);
    com::write_out(cpu, out, new);
    Some(S_OK)
}

#[cfg(test)]
mod tests {
    use super::parse;

    /// The values of the probe's six verbs (`fixtures/probe-ole-data`).
    #[test]
    fn a_verbs_value_has_a_name_flags_and_attributes() {
        assert_eq!(parse("&Edit,8,3"), ("&Edit", 8, 3));
        assert_eq!(parse("Hide,1,0"), ("Hide", 1, 0));
        assert_eq!(parse("One, 4"), ("One", 4, 2));
        assert_eq!(parse("No numbers"), ("No numbers", 0, 2));
        assert_eq!(parse(""), ("", 0, 2));
    }
}
