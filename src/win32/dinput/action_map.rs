//! DirectInput 8's action maps: a program names its actions by what they
//! mean (a key, a mouse's axis, a genre's "steer"), and DirectInput maps
//! them to the objects of the devices. EnumDevicesBySemantics gives the
//! devices, BuildActionMap fills in which object each action of a
//! DIACTIONFORMAT is on, and SetActionMap makes the map the device's data
//! format: a DWORD for each action, in their order, whose events carry
//! the action's uAppData.
//!
//! What they do is what DirectX 9.0c does on Windows 98 SE
//! (fixtures/probe-dinput8-action-maps). The keyboard's keys and the
//! mouse's relative axes and buttons are mapped. A genre's actions aren't
//! put on a joystick, and ConfigureDevices, which shows and changes the
//! maps, isn't there (#378). Windows keeps the maps that SetActionMap
//! saves for a user in files; here they last as long as the Windows that
//! is running.

use super::device::{self, dev};
use super::objects::{self, Format, KEYBOARD, MOUSE, Obj};
use super::{
    DEVICE, DI_NOEFFECT, DI_OK, DIERR_ACQUIRED, DIERR_INVALIDPARAM, initialized, is_wide,
    new_object, release_object, result, state,
};
use crate::cpu::Cpu;
use crate::win32::com::{E_OUTOFMEMORY, Guid};
use crate::win32::kernel32::{read_wide_string, wide_to_ansi};
use crate::win32::task::{self, Next, Task};

/// The sizes of DIACTIONFORMATA, whose last field is the map's name in
/// MAX_PATH characters, of DIACTIONFORMATW and of DIACTION.
const FORMAT_SIZE: u32 = 328;
const FORMAT_SIZE_W: u32 = FORMAT_SIZE + 260;
const ACTION_SIZE: u32 = 40;

/// Where DIACTIONFORMAT has its fields after the first five DWORDs.
const F_GUID: u32 = 20;
const F_GENRE: u32 = 36;
const F_BUFFER: u32 = 40;
const F_INSTANCE: u32 = 52;
const F_TIME: u32 = 56;
const F_CRC: u32 = 64;

/// Where DIACTION has its fields after the first two.
const A_FLAGS: u32 = 8;
const A_NAME: u32 = 12;
const A_GUID: u32 = 16;
const A_OBJECT: u32 = 32;
const A_HOW: u32 = 36;

/// DIACTION's flags.
const DIA_FORCEFEEDBACK: u32 = 0x01;
const DIA_APPMAPPED: u32 = 0x02;
const DIA_APPNOMAP: u32 = 0x04;
const DIA_VALID: u32 = 0x1F;

/// How an action came to its object (dwHow).
const DIAH_USERCONFIG: u32 = 0x01;
const DIAH_APPREQUESTED: u32 = 0x02;
const DIAH_DEFAULT: u32 = 0x20;
const DIAH_ERROR: u32 = 0x8000_0000;

/// BuildActionMap's flags, one of them at most.
const DIDBAM_PRESERVE: u32 = 1;
const DIDBAM_INITIALIZE: u32 = 2;
const DIDBAM_HWDEFAULTS: u32 = 4;

/// SetActionMap's, one of them at most.
const DIDSAM_NOUSER: u32 = 1;
const DIDSAM_FORCESAVE: u32 = 2;

/// EnumDevicesBySemantics's.
const DIEDBSFL_THISUSER: u32 = 0x10;
const DIEDBSFL_FORCEFEEDBACK: u32 = 0x100;
const DIEDBSFL_AVAILABLEDEVICES: u32 = 0x1000;
const DIEDBSFL_VALID: u32 = 0x7110;

/// What its callback learns of a device: it has an object for one of the
/// actions; the user had it with this map before, or not.
const DIEDBS_MAPPEDPRI1: u32 = 0x01;
const DIEDBS_RECENTDEVICE: u32 = 0x10;
const DIEDBS_NEWDEVICE: u32 = 0x20;

const DIENUM_STOP: u32 = 0;

/// A map that SetActionMap gave a device for a user.
#[derive(Clone, Debug, Default)]
pub struct UserMap {
    user: Vec<u8>,
    map: [u8; 16],
    kind: u32,
    /// The actions' semantics with the objects they were on, by their
    /// dwTypes; None while SetActionMap has kept no map for the user.
    saved: Option<Vec<(u32, u32)>>,
    /// When it was saved, as a FILETIME.
    time: u64,
}

crate::state_fields!(UserMap {
    user,
    map,
    kind,
    saved,
    time
});

/// An action of a DIACTIONFORMAT, and where its DIACTION is.
#[derive(Clone, Copy)]
struct Action {
    at: u32,
    data: u32,
    semantic: u32,
    flags: u32,
    guid: Guid,
    object: u32,
    how: u32,
}

/// A DIACTIONFORMAT.
struct ActionFormat {
    at: u32,
    data_size: u32,
    guid: Guid,
    buffer: u32,
    actions: Vec<Action>,
}

/// Whether DirectInput knows `semantic` in a map of the genre whose
/// number is `genre`: a key, something of a mouse, the genre's own, any
/// device's (DIAXIS_ANY_X_1 and the like), or anything of voice (8 in the
/// probe), which no device here has.
fn known(semantic: u32, genre: u32) -> bool {
    match semantic >> 24 {
        0x81 => semantic & 0x00FF_FF00 == 0x400,
        0x82 => match semantic & 0x00FF_FFFF {
            0x200 | 0x204 | 0x208 | 0x300 | 0x304 | 0x308 => true,
            button => (0x40C..=0x413).contains(&button),
        },
        0x83 | 0xFF => true,
        g => g == genre,
    }
}

/// The object of a device of `kind` that `semantic` names, by its place
/// in `objs`: a key, or the mouse's relative axis or button. None for
/// what the device doesn't have, as the mouse's wheel.
fn object_for(kind: u32, objs: &[Obj], semantic: u32) -> Option<usize> {
    let (class, place) = (semantic >> 24, semantic & 0xFF);
    let kind_of_object = semantic >> 8 & 0xFFFF;
    match (kind, class) {
        (KEYBOARD, 0x81) => objs.iter().position(|o| o.ofs == place),
        (MOUSE, 0x82) => objs.iter().position(|o| {
            o.ofs == place
                && match kind_of_object {
                    3 => o.is_axis(),
                    4 => o.is_button(),
                    _ => false,
                }
        }),
        _ => None,
    }
}

/// Read the DIACTIONFORMAT at `at`, the W form if `wide`. It is wrong if
/// two actions have one semantic. An action whose semantic or flags
/// aren't known is marked with DIAH_ERROR.
fn read(cpu: &mut Cpu, at: u32, wide: bool) -> Result<ActionFormat, u32> {
    let size = if wide { FORMAT_SIZE_W } else { FORMAT_SIZE };
    if at == 0 || !cpu.bus.guest_probe(at, size as usize, true) {
        return Err(DIERR_INVALIDPARAM);
    }
    let word = |cpu: &mut Cpu, i: u32| cpu.bus.guest_read_32(at + i);
    let (data_size, count, first) = (word(cpu, 8), word(cpu, 12), word(cpu, 16));
    let genre = word(cpu, F_GENRE) >> 24;
    let guid = Guid::read(cpu, at + F_GUID).ok_or(DIERR_INVALIDPARAM)?;
    let bytes = count.checked_mul(ACTION_SIZE).ok_or(DIERR_INVALIDPARAM)?;
    if word(cpu, 0) != size
        || word(cpu, 4) != ACTION_SIZE
        || count == 0
        || data_size != count * 4
        || guid == Guid::default()
        || !(0x01..=0x29).contains(&genre)
        || first == 0
        || !cpu.bus.guest_probe(first, bytes as usize, true)
    {
        return Err(DIERR_INVALIDPARAM);
    }
    let mut actions: Vec<Action> = Vec::with_capacity(count as usize);
    for i in 0..count {
        let at = first + i * ACTION_SIZE;
        let guid = Guid::read(cpu, at + A_GUID).ok_or(DIERR_INVALIDPARAM)?;
        let word = |cpu: &mut Cpu, i: u32| cpu.bus.guest_read_32(at + i);
        let action = Action {
            at,
            data: word(cpu, 0),
            semantic: word(cpu, 4),
            flags: word(cpu, 8),
            guid,
            object: word(cpu, A_OBJECT),
            how: word(cpu, A_HOW),
        };
        if !known(action.semantic, genre) || action.flags & !DIA_VALID != 0 {
            cpu.bus.guest_write_32(at + A_HOW, DIAH_ERROR);
            return Err(DIERR_INVALIDPARAM);
        }
        actions.push(action);
    }
    let mut semantics: Vec<u32> = actions.iter().map(|a| a.semantic).collect();
    semantics.sort_unstable();
    if semantics.windows(2).any(|w| w[0] == w[1]) {
        return Err(DIERR_INVALIDPARAM);
    }
    Ok(ActionFormat {
        at,
        data_size,
        guid,
        buffer: word(cpu, F_BUFFER),
        actions,
    })
}

/// The user a program names with the string at `at`, in Unicode if
/// `wide`, with an empty name for NULL, as EnumDevicesBySemantics takes it
/// where it looks for a kept map (10 in the probe).
fn user(cpu: &mut Cpu, at: u32, wide: bool) -> Result<Vec<u8>, u32> {
    let name = if at == 0 {
        Vec::new()
    } else if wide {
        let units = read_wide_string(cpu, at).ok_or(DIERR_INVALIDPARAM)?;
        wide_to_ansi(cpu, &units)
    } else {
        if !cpu.bus.guest_probe(at, 1, false) {
            return Err(DIERR_INVALIDPARAM);
        }
        cpu.bus.guest_read_asciiz(at, 256)
    };
    Ok(name)
}

/// The user that BuildActionMap and SetActionMap are for: who logged on
/// for NULL. An empty name is one of its own (10 in the probe).
fn user_or_logon(cpu: &mut Cpu, at: u32, wide: bool) -> Result<Vec<u8>, u32> {
    match at {
        0 => Ok(crate::win32::advapi32::logon_name(cpu).unwrap_or_default()),
        _ => user(cpu, at, wide),
    }
}

/// A number made of which object each action is on, by which SetActionMap
/// knows whether the map is as BuildActionMap left it (dwCRC). Never 0.
fn checksum(actions: impl Iterator<Item = (u32, Guid, u32, u32)>) -> u32 {
    let mut sum = 0x811C_9DC5u32;
    for (semantic, guid, object, how) in actions {
        let words = [semantic, object, how].map(u32::to_le_bytes);
        for &byte in guid.0.iter().chain(words.iter().flatten()) {
            sum = (sum ^ byte as u32).wrapping_mul(0x0100_0193);
        }
    }
    sum.max(1)
}

/// IDirectInputDevice8::BuildActionMap(format, user, flags): each action
/// gets the device and the object it is on, or neither. DI_NOEFFECT when
/// none is on this device. The actions are where the user last had them,
/// if SetActionMap saved that and the flags don't ask for the defaults;
/// with DIDBAM_PRESERVE, those that are on something stay.
/// DIDBAM_INITIALIZE and DIDBAM_HWDEFAULTS take the actions' own flags
/// away, DIA_APPNOMAP included: Need for Speed Underground 2 sets that on
/// "accelerate" with the Up arrow before such a call (6 and 7 in the
/// probe).
pub fn build_action_map(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (this, at, name, flags) = (args[0], args[1], args[2], args[3]);
    let r = (|| {
        let id = device::ready(cpu, this)?;
        let wide = is_wide(cpu, this);
        if !matches!(
            flags,
            0 | DIDBAM_PRESERVE | DIDBAM_INITIALIZE | DIDBAM_HWDEFAULTS
        ) {
            return Err(DIERR_INVALIDPARAM);
        }
        let user = user_or_logon(cpu, name, wide)?;
        let format = read(cpu, at, wide)?;
        let d = dev(cpu, id);
        let (kind, objs) = (d.kind, d.objects());
        let me = objects::instance_guid(kind);
        let saved = (flags != DIDBAM_HWDEFAULTS)
            .then(|| find(&state(cpu).maps, &user, &format.guid, kind))
            .flatten()
            .and_then(|i| Some((state(cpu).maps[i].saved.clone()?, state(cpu).maps[i].time)));
        let mut mapped = false;
        let mut sums = Vec::new();
        for a in &format.actions {
            // These two map every action anew, and take its flags away.
            let anew = matches!(flags, DIDBAM_INITIALIZE | DIDBAM_HWDEFAULTS);
            let own = if anew { 0 } else { a.flags };
            let (guid, object, how) = if own & DIA_APPMAPPED != 0 {
                // The program said which object the action is on.
                (me, a.object, DIAH_APPREQUESTED)
            } else if flags == DIDBAM_PRESERVE && a.how != 0 && a.guid != Guid::default() {
                (a.guid, a.object, a.how)
            } else {
                match place(
                    a.semantic,
                    own,
                    kind,
                    &objs,
                    saved.as_ref().map(|(s, _)| &s[..]),
                ) {
                    Some((object, how)) => (me, object, how),
                    None => (Guid::default(), a.object, 0),
                }
            };
            mapped |= guid == me && how != 0;
            cpu.bus.guest_write_32(a.at + A_FLAGS, own);
            guid.write(cpu, a.at + A_GUID);
            cpu.bus.guest_write_32(a.at + A_OBJECT, object);
            cpu.bus.guest_write_32(a.at + A_HOW, how);
            sums.push((a.semantic, guid, object, how));
        }
        let time = saved.map_or(u64::MAX, |(_, time)| time);
        cpu.bus.guest_write_32(at + F_TIME, time as u32);
        cpu.bus.guest_write_32(at + F_TIME + 4, (time >> 32) as u32);
        cpu.bus
            .guest_write_32(at + F_CRC, checksum(sums.into_iter()));
        Ok(if mapped { DI_OK } else { DI_NOEFFECT })
    })();
    result(r)
}

/// The dwType of the object that an action with `semantic` and `flags` is
/// on by itself, on a device of `kind` with the objects `objs`, and how it
/// came there: where the user's `saved` map has it, if there is one.
fn place(
    semantic: u32,
    flags: u32,
    kind: u32,
    objs: &[Obj],
    saved: Option<&[(u32, u32)]>,
) -> Option<(u32, u32)> {
    // No device here has force feedback.
    if flags & (DIA_APPNOMAP | DIA_FORCEFEEDBACK) != 0 {
        return None;
    }
    if let Some(saved) = saved {
        let &(_, object) = saved.iter().find(|&&(s, _)| s == semantic)?;
        return Some((object, DIAH_USERCONFIG));
    }
    let k = object_for(kind, objs, semantic)?;
    Some((objs[k].ty, DIAH_DEFAULT))
}

/// The user that SetActionMap gave the device of `kind` to.
pub(super) fn owner(cpu: &mut Cpu, kind: u32) -> Option<&Vec<u8>> {
    state(cpu).owners.iter().find(|o| o.0 == kind).map(|o| &o.1)
}

/// The place in `maps` of the map `guid` of `user` on a device of
/// `kind`. A name's case doesn't count here, as it does for the device's
/// owner (9 in the probe).
fn find(maps: &[UserMap], user: &[u8], guid: &Guid, kind: u32) -> Option<usize> {
    maps.iter()
        .position(|m| m.kind == kind && m.map == guid.0 && m.user.eq_ignore_ascii_case(user))
}

/// IDirectInputDevice8::SetActionMap(format, user, flags): the map's
/// actions on this device become its data format, a DWORD each, and its
/// buffer gets the map's size. The device is the user's from then on. The
/// map is kept for the user if it isn't as BuildActionMap made it, or if
/// the call names the user: one that is as it was made wasn't kept in any
/// of the probe's calls with NULL (3, 4, 10), and was in most with a name
/// (5, 9, 10).
/// DIDSAM_NOUSER only takes the device from its user.
pub fn set_action_map(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (this, at, name, flags) = (args[0], args[1], args[2], args[3]);
    let r = (|| {
        let id = device::ready(cpu, this)?;
        let wide = is_wide(cpu, this);
        if !matches!(flags, 0 | DIDSAM_NOUSER | DIDSAM_FORCESAVE) {
            return Err(DIERR_INVALIDPARAM);
        }
        let user = user_or_logon(cpu, name, wide)?;
        let format = read(cpu, at, wide)?;
        if dev(cpu, id).acquired {
            return Err(DIERR_ACQUIRED);
        }
        let kind = dev(cpu, id).kind;
        if flags == DIDSAM_NOUSER {
            state(cpu).owners.retain(|o| o.0 != kind);
            return Ok(DI_OK);
        }
        let objs = dev(cpu, id).objects();
        let me = objects::instance_guid(kind);
        // Where the format has each object, and the data of its action.
        let mut offsets = vec![objects::NONE; objs.len()];
        let mut data = vec![device::NO_APP_DATA; objs.len()];
        let mut mapped = Vec::new();
        for (i, a) in format.actions.iter().enumerate() {
            if a.guid != me || a.how == 0 {
                continue;
            }
            let k = device::find_by_id(&objs, a.object).ok_or(DIERR_INVALIDPARAM)?;
            if offsets[k] != objects::NONE {
                return Err(DIERR_INVALIDPARAM);
            }
            offsets[k] = 4 * i as u32;
            data[k] = a.data;
            mapped.push((a.semantic, a.object));
        }
        let sum = checksum(
            format
                .actions
                .iter()
                .map(|a| (a.semantic, a.guid, a.object, a.how)),
        );
        let changed = flags == DIDSAM_FORCESAVE || sum != cpu.bus.guest_read_32(format.at + F_CRC);
        if mapped.is_empty() && !changed {
            // Nothing of the map is on this device, which can't be
            // acquired then.
            dev(cpu, id).format = None;
            return Ok(DI_NOEFFECT);
        }
        let d = dev(cpu, id);
        d.format = (!mapped.is_empty()).then_some(Format {
            size: format.data_size,
            flags: 0,
            offsets,
            povs: Vec::new(),
        });
        d.app_data = data;
        d.buffer_size = format.buffer;
        d.queue.clear();
        let time = crate::win32::kernel32::time::file_time_now(cpu);
        let s = state(cpu);
        s.owners.retain(|o| o.0 != kind);
        s.owners.push((kind, user.clone()));
        let i = find(&s.maps, &user, &format.guid, kind).unwrap_or_else(|| {
            s.maps.push(UserMap {
                user,
                map: format.guid.0,
                kind,
                ..UserMap::default()
            });
            s.maps.len() - 1
        });
        if changed || name != 0 {
            s.maps[i].saved = Some(mapped);
            s.maps[i].time = time;
        }
        Ok(DI_OK)
    })();
    result(r)
}

/// The enumeration's variables: the callback and its reference, the
/// DirectInput object, its version, whether the Unicode interface asked,
/// the device the callback has, and how many devices it had; then each
/// device's kind and what the callback learns of it.
const V_CALLBACK: usize = 0;
const V_REF: usize = 1;
const V_PARENT: usize = 2;
const V_VERSION: usize = 3;
const V_WIDE: usize = 4;
const V_DEVICE: usize = 5;
const V_AT: usize = 6;
const V_LIST: usize = 7;

/// IDirectInput8::EnumDevicesBySemantics(user, format, callback, ref,
/// flags): the callback gets each device that is there, joysticks first,
/// then the keyboard and the mouse, whatever the map has on it, with a
/// device made for it. With DIEDBSFL_THISUSER it gets those that are the
/// user's, with DIEDBSFL_AVAILABLEDEVICES those that are nobody's, and
/// with DIEDBSFL_FORCEFEEDBACK none.
pub fn enum_by_semantics(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (this, name, at, callback, reference, flags) =
        (args[0], args[1], args[2], args[3], args[4], args[5]);
    let r = (|| {
        let (id, version) = initialized(cpu, this)?;
        let wide = is_wide(cpu, this);
        if callback == 0 || flags & !DIEDBSFL_VALID != 0 {
            return Err(DIERR_INVALIDPARAM);
        }
        let user = user(cpu, name, wide)?;
        // For NULL, DIEDBSFL_THISUSER is about who logged on (1 in the
        // probe).
        let whose = user_or_logon(cpu, name, wide)?;
        let format = read(cpu, at, wide)?;
        let instance = cpu.bus.guest_read_32(at + F_INSTANCE);
        for a in &format.actions {
            let name = cpu.bus.guest_read_32(a.at + A_NAME);
            // Windows reads an ANSI name as Unicode here, and refuses one
            // whose memory ends before 16 zero bits. That isn't done.
            if instance == 0 && name != 0 && !cpu.bus.guest_probe(name, 1, false) {
                // The call fails, and the program gets no exception (1 in
                // the probe). A page that the system puts there stays
                // faulted, and the call runs again after it.
                cpu.bus.take_access_violation();
                return Err(DIERR_INVALIDPARAM);
            }
            if a.how != 0 && a.guid == Guid::default() {
                return Err(DIERR_INVALIDPARAM);
            }
        }
        let mut vars = vec![callback, reference, id, version, wide as u32, 0, 0];
        if flags & DIEDBSFL_FORCEFEEDBACK != 0 {
            return Ok((vars, objects::INSTANCE_SIZE));
        }
        let mut kinds = objects::present(cpu, version);
        kinds.sort_by_key(|&k| match k {
            KEYBOARD => 1,
            MOUSE => 2,
            _ => 0,
        });
        for kind in kinds {
            let owner = owner(cpu, kind);
            let mine = owner.is_some_and(|o| *o == whose);
            let asked = flags & (DIEDBSFL_THISUSER | DIEDBSFL_AVAILABLEDEVICES);
            let wanted = asked == 0
                || asked & DIEDBSFL_THISUSER != 0 && mine
                || asked & DIEDBSFL_AVAILABLEDEVICES != 0 && owner.is_none();
            if !wanted {
                continue;
            }
            let maps = &state(cpu).maps;
            let known =
                find(maps, &user, &format.guid, kind).is_some_and(|i| maps[i].saved.is_some());
            let objs = objects::objects(kind, objects::shape(cpu, kind, true));
            let mapped = format
                .actions
                .iter()
                .any(|a| place(a.semantic, a.flags, kind, &objs, None).is_some());
            let mut about = if known {
                DIEDBS_RECENTDEVICE
            } else {
                DIEDBS_NEWDEVICE
            };
            if mapped {
                about |= DIEDBS_MAPPEDPRI1;
            }
            vars.extend([kind, about]);
        }
        Ok((vars, instance_size(wide)))
    })();
    match r {
        Ok((vars, size)) => task::start(cpu, task::DI_SEMANTICS, vars, size),
        Err(e) => result(Err(e)),
    }
}

/// The size of DIDEVICEINSTANCEA, or of the W form if `wide`.
fn instance_size(wide: bool) -> u32 {
    let (size, _) = objects::INSTANCE_SIZES[if wide { 2 } else { 0 }];
    size
}

/// A step of EnumDevicesBySemantics: the callback said whether to go on
/// (`value`), and the device it had goes unless it kept it.
pub fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    if t.var(V_DEVICE) != 0 {
        release_object(cpu, t.var(V_DEVICE));
        t.set(V_DEVICE, 0);
        if value == DIENUM_STOP {
            return Next::Done(DI_OK);
        }
    }
    let at = V_LIST + 2 * t.var(V_AT) as usize;
    let (Some(&kind), Some(&about)) = (t.vars.get(at), t.vars.get(at + 1)) else {
        return Next::Done(DI_OK);
    };
    let left = (t.vars.len() - at) as u32 / 2 - 1;
    let (parent, version, wide) = (t.var(V_PARENT), t.var(V_VERSION), t.var(V_WIDE) != 0);
    t.set(V_AT, t.var(V_AT) + 1);
    let shape = objects::shape(cpu, kind, true);
    let made = device::Device::new(parent, kind, shape);
    let Some(this) = new_object(cpu, DEVICE, true, version, Some(made), wide) else {
        return Next::Done(E_OUTOFMEMORY);
    };
    if let Some(o) = state(cpu).object_mut(parent) {
        o.refs += 1;
    }
    let id = super::object_of(cpu, this, DEVICE).unwrap_or(0);
    t.set(V_DEVICE, id);
    let bytes = objects::instance(kind, shape, instance_size(wide), version, wide);
    cpu.bus.guest_write_bytes(t.scratch, &bytes);
    let args = [t.scratch, this, about, left, t.var(V_REF)];
    Next::call(t.var(V_CALLBACK), &args, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// fixtures/probe-dinput8-action-maps, 2 and 5: the objects that the
    /// keyboard and a mouse without a wheel have for some semantics, and
    /// which semantics a racing game's map may have.
    #[test]
    fn semantics_name_the_objects_they_do_on_windows_98() {
        let keys = objects::objects(KEYBOARD, (0, 126));
        let mouse = objects::objects(MOUSE, (2, 3));
        let on = |kind, semantic, flags| {
            let objs = if kind == KEYBOARD { &keys } else { &mouse };
            place(semantic, flags, kind, objs, None).map(|(object, _)| object)
        };
        assert_eq!(on(KEYBOARD, 0x8100_04C8, 0), Some(0xC804));
        assert_eq!(on(KEYBOARD, 0x8100_047F, 0), None);
        assert_eq!(on(KEYBOARD, 0x8100_041E, DIA_APPNOMAP), None);
        assert_eq!(on(KEYBOARD, 0x8100_041E, DIA_FORCEFEEDBACK), None);
        assert_eq!(on(KEYBOARD, 0x8200_040C, 0), None);
        assert_eq!(on(MOUSE, 0x8200_0304, 0), Some(0x101));
        assert_eq!(on(MOUSE, 0x8200_040C, 0), Some(0x304));
        // The wheel, and an absolute axis.
        assert_eq!(on(MOUSE, 0x8200_0308, 0), None);
        assert_eq!(on(MOUSE, 0x8200_0200, 0), None);
        // DIVOICE_TRANSMIT.
        assert_eq!(on(KEYBOARD, 0x8300_040D, 0), None);
        assert_eq!(on(MOUSE, 0x8300_040D, 0), None);
        for semantic in [
            0x0100_8A01,
            0xFF00_C201,
            0x8200_0200,
            0x8100_047F,
            0x8300_040D,
            0x8301_0401,
        ] {
            assert!(known(semantic, 1), "{semantic:X}");
        }
        for semantic in [0, 0x0200_8A01, 0x1234_5678, 0x8100_0021] {
            assert!(!known(semantic, 1), "{semantic:X}");
        }
    }
}
