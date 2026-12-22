//! CCmdTarget's and CWnd's virtual methods for OLE, and the maps that
//! CCmdTarget returns. The answers are those for a class that adds none
//! of its own. See fixtures/probe-mfc42-classes for the Windows 98 SE
//! observations.

use super::super::Process;
use super::super::task::{self, Next, Task};
use super::{Cpu, address, get, hwnd, index, member, put, state, stubs};
use crate::bus::Bus;

pub(super) const FINAL: u32 = 74;

/// The variable with the maps, and the one with CCmdTarget's own table.
const MAPS: usize = 50;
const TABLE: usize = 51;

const DELETE_SLOT: u32 = 1;
const DESTROY_SLOT: u32 = 24;
const POST_NC_DESTROY_SLOT: u32 = 43;

/// CDialog's field that SetOccDialogInfo sets.
const OCC_INFO: u32 = 92;

const TYPE_E_CANTLOADLIBRARY: u32 = 0x8002_9C4A;

const COMMAND: u32 = 0;
const DISPATCH: u32 = 0x08;
const CONNECTION: u32 = 0x18;
const INTERFACE: u32 = 0x20;
const EVENT_SINK: u32 = 0x28;
const DISPATCH_PART: u32 = 0x40;
/// The end of the interface and connection maps: no ID, and the offset -1.
const PART_END: u32 = 0x48;
const IID: u32 = 0x50;
/// Zeros: the end of the command map.
const NONE: u32 = 0x60;
/// The end of the dispatch and event sink maps, up to ten words: the
/// member's ID and the property's offset are -1, as are the event sink's
/// two control IDs after them, and the rest is 0.
const MEMBER_END: u32 = 0x70;
/// The words that the dispatch map's third and fourth word and the event
/// sink map's third point at, which are -1.
const POINTED_AT: u32 = 0xA0;
pub(super) const MAPS_SIZE: u32 = 0xAC;

const IID_IDISPATCH: [u32; 4] = [0x0002_0400, 0, 0xC0, 0x4600_0000];

/// Where CCmdTarget keeps its IDispatch.
const DISPATCH_OFFSET: u32 = 16;

/// CCmdTarget's virtual methods and their slots, but for OnCmdMsg and
/// GetMessageMap, which each class's table sets.
pub(super) const METHODS: &[(u32, &str)] = &[
    (6, "CCmdTarget_OnFinalRelease"),
    (7, "CCmdTarget_IsInvokeAllowed"),
    (8, "CCmdTarget_GetDispatchIID"),
    (9, "CCmdTarget_GetTypeInfoCount"),
    (10, "CCmdTarget_GetTypeLibCache"),
    (11, "CCmdTarget_GetTypeLib"),
    (13, "CCmdTarget_GetCommandMap"),
    (14, "CCmdTarget_GetDispatchMap"),
    (15, "CCmdTarget_GetConnectionMap"),
    (16, "CCmdTarget_GetInterfaceMap"),
    (17, "CCmdTarget_GetEventSinkMap"),
    (18, "CCmdTarget_OnCreateAggregates"),
    (19, "CCmdTarget_GetInterfaceHook"),
    (20, "CCmdTarget_GetExtraConnectionPoints"),
    (21, "CCmdTarget_GetConnectionHook"),
];

/// CWnd's, which replace or follow CCmdTarget's, and which CDialog's table
/// starts from. Slots that only answer 0 hold the same functions as
/// CCmdTarget's that do, as in MFC42 6.00.
pub(super) const WINDOW_METHODS: &[(u32, &str)] = &[
    (6, "CWnd_OnFinalRelease"),
    (DESTROY_SLOT, "CWnd_DestroyWindow"),
    (28, "CCmdTarget_GetInterfaceHook"),
    (39, "CWnd_OnAmbientProperty"),
    (46, "CCmdTarget_GetTypeInfoCount"),
    (47, "CWnd_SetOccDialogInfo"),
];

/// CWnd's own: slot 45, which answers 1 and where CDialog has another
/// function.
pub(super) const WINDOW_ONLY_METHODS: &[(u32, &str)] = &[(45, "CCmdTarget_OnCreateAggregates")];

fn maps() -> u32 {
    stubs::var_address(index(), MAPS)
}

/// Write the methods into the table at `table`.
pub(super) fn fill(cpu: &mut Cpu, table: u32, methods: &[(u32, &str)]) {
    for &(slot, name) in methods {
        let method = address(cpu, name);
        put(cpu, table + slot * 4, method);
    }
}

/// The maps, whose base is the function `end`: it returns none.
pub(super) fn init_maps(bus: &mut Bus, process: &mut Process, end: u32) -> Option<()> {
    let at = maps();
    let none = at + NONE;
    let words = [
        (COMMAND, end),
        (COMMAND + 4, none),
        (DISPATCH, end),
        (DISPATCH + 4, at + MEMBER_END),
        (DISPATCH + 8, at + POINTED_AT),
        (DISPATCH + 12, at + POINTED_AT + 4),
        (CONNECTION, end),
        (CONNECTION + 4, at + PART_END),
        (INTERFACE, end),
        (INTERFACE + 4, at + DISPATCH_PART),
        (EVENT_SINK, end),
        (EVENT_SINK + 4, at + MEMBER_END),
        (EVENT_SINK + 8, at + POINTED_AT + 8),
        (DISPATCH_PART, at + IID),
        (DISPATCH_PART + 4, DISPATCH_OFFSET),
        (PART_END + 4, u32::MAX),
        (MEMBER_END + 4, u32::MAX),
        (MEMBER_END + 24, u32::MAX),
        (MEMBER_END + 32, u32::MAX),
        (MEMBER_END + 36, u32::MAX),
        (POINTED_AT, u32::MAX),
        (POINTED_AT + 4, u32::MAX),
        (POINTED_AT + 8, u32::MAX),
    ];
    for (offset, word) in words {
        process.memory.write_32(bus, at + offset, word)?;
    }
    for (i, word) in IID_IDISPATCH.into_iter().enumerate() {
        process
            .memory
            .write_32(bus, at + IID + i as u32 * 4, word)?;
    }
    Some(())
}

/// CCmdTarget's fields and their offsets in a new object: one reference,
/// two that are 0, no IDispatch yet, one that is 1, one that is 0 and the
/// module state.
pub(super) fn fields() -> [(u32, u32); 7] {
    [
        (4, 1),
        (8, 0),
        (12, 0),
        (16, 0),
        (20, 1),
        (24, 0),
        (28, state()),
    ]
}
pub(super) fn init_fields(cpu: &mut Cpu, obj: u32) {
    for (offset, field) in fields() {
        put(cpu, obj.wrapping_add(offset), field);
    }
}

pub(super) fn construct(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let table = stubs::var_address(index(), TABLE);
    fill(cpu, table, METHODS);
    let own = [
        (0, "TargetClass"),
        (5, "CCmdTarget_OnCmdMsg"),
        (12, "DialogTargetMap"),
    ];
    fill(cpu, table, &own);
    put(cpu, obj, table);
    init_fields(cpu, obj);
    Some(obj)
}

pub(super) fn command_map(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(maps() + COMMAND)
}

pub(super) fn dispatch_map(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(maps() + DISPATCH)
}

pub(super) fn connection_map(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(maps() + CONNECTION)
}

pub(super) fn interface_map(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(maps() + INTERFACE)
}

pub(super) fn event_sink_map(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(maps() + EVENT_SINK)
}

// GetTypeLib leaves the pointer it was given as it was.
pub(super) fn type_library(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(TYPE_E_CANTLOADLIBRARY)
}

// The last reference to a CCmdTarget deletes it, by its own destructor.
pub(super) fn final_release(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let vars = vec![FINAL, cpu.ecx(), DELETE_SLOT];
    task::start(cpu, task::MFC42, vars, 0)
}

// A CWnd destroys its window instead, and without one says that it is
// gone, which a class may delete itself on.
pub(super) fn window_final_release(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    let table = get(cpu, obj);
    let slot = if hwnd(cpu, obj) != 0 {
        // The table of an older saved machine has no DestroyWindow.
        if get(cpu, table.wrapping_add(DESTROY_SLOT * 4)) == 0 {
            return super::destroy_window(cpu, &[]);
        }
        DESTROY_SLOT
    } else {
        POST_NC_DESTROY_SLOT
    };
    task::start(cpu, task::MFC42, vec![FINAL, obj, slot], 0)
}

pub(super) fn final_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    // The method may have deleted the object and given its memory back, so
    // nothing reads it after the call. An empty slot goes on at step 1.
    if t.step != 0 {
        return Next::Done(0);
    }
    let (obj, slot) = (t.var(1), t.var(2));
    let args: &[u32] = if slot == DELETE_SLOT { &[1] } else { &[] };
    member(cpu, obj, slot, args, 1)
}

pub(super) fn set_dialog_info(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let obj = cpu.ecx();
    put(cpu, obj.wrapping_add(OCC_INFO), args[0]);
    Some(1)
}

/// OnAmbientProperty(site, property, value) answers for the container of
/// an ActiveX control, which the built-in MFC42 doesn't have, so no site
/// exists that a caller could pass: it says that it has no value. The
/// function of Windows 98 SE faults without a site.
pub(super) fn ambient_property(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}
