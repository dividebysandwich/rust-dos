//! SHDOCVW.DLL: the built-in Microsoft WebBrowser ActiveX control
//! (`CLSID_WebBrowser`, `{8856F961-340A-11D0-A96B-00C04FD705A2}`).
//!
//! Hosts local HTML pages (with JPEG/GIF/PNG images, tables, floating
//! sidebars, and synchronous `document.write` `<script>` blocks) inside a
//! Win32 child window embedded via `IOleObject` / `IOleInPlaceObject`.
//! Used by Delphi (`TWebBrowser`), VB, and MFC apps such as Das Geheimnis
//! der Ringe's Lexikon, Links and Grußkarten modules.

mod html;
mod render;
mod script;
mod table;

use super::com::{
    self, E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, E_OUTOFMEMORY, E_POINTER, Guid, S_FALSE, S_OK,
};
use super::gdi32::{self, Rect};
use super::ole32;
use super::oleaut32;
use super::stubs::{self, Dll};
use super::task::{self, Next, Task};
use super::user32::{self, defwnd};
use crate::cpu::Cpu;
use std::collections::HashMap;

/// The W32 save-state version that first saves `Process::shdocvw`.
pub(super) const SAVED: u16 = 197;

pub(super) static DLL: Dll = Dll {
    name: "SHDOCVW.DLL",
    base: 0xBF34_0000,
    apis: table::APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: table::VTABLES,
    resources: None,
};

// Class IDs.
pub(super) const CLSID_WEBBROWSER: Guid = Guid::new(
    0x8856_F961,
    0x340A,
    0x11D0,
    [0xA9, 0x6B, 0x00, 0xC0, 0x4F, 0xD7, 0x05, 0xA2],
);
const CLSID_WEBBROWSER_V1: Guid = Guid::new(
    0xEAB2_2AC3,
    0x30C1,
    0x11CF,
    [0xA7, 0xEB, 0x00, 0x00, 0xC0, 0x5B, 0xAE, 0x0B],
);

// Interface IDs.
const IID_IDISPATCH: Guid = Guid::new(0x0002_0400, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IWEBBROWSER: Guid = Guid::new(
    0xEAB2_2AC1,
    0x30C1,
    0x11CF,
    [0xA7, 0xEB, 0x00, 0x00, 0xC0, 0x5B, 0xAE, 0x0B],
);
const IID_IWEBBROWSERAPP: Guid = Guid::new(0x0002_DF05, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IWEBBROWSER2: Guid = Guid::new(
    0xD30C_1661,
    0xCDAF,
    0x11D0,
    [0x8A, 0x3E, 0x00, 0xC0, 0x4F, 0xC9, 0xE2, 0x6E],
);
const IID_IOLEOBJECT: Guid = Guid::new(0x0000_0112, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IOLEWINDOW: Guid = Guid::new(0x0000_0114, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IOLEINPLACEOBJECT: Guid = Guid::new(0x0000_0113, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IOLEINPLACEACTIVEOBJECT: Guid =
    Guid::new(0x0000_0117, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IOLEINPLACESITE: Guid = Guid::new(0x0000_0119, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IOLECONTROL: Guid = Guid::new(
    0xB196_B288,
    0xBAB4,
    0x101A,
    [0xB6, 0x9C, 0x00, 0xAA, 0x00, 0x34, 0x1D, 0x07],
);
const IID_IPERSIST: Guid = Guid::new(0x0000_010C, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IPERSISTSTREAMINIT: Guid = Guid::new(
    0x7FD5_2380,
    0x4E07,
    0x101B,
    [0xAE, 0x2D, 0x08, 0x00, 0x2B, 0x2E, 0xC7, 0x13],
);
const IID_IPERSISTSTORAGE: Guid = Guid::new(0x0000_010A, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IPERSISTPROPERTYBAG: Guid = Guid::new(
    0x37D8_4F60,
    0x42CB,
    0x11CE,
    [0x81, 0x35, 0x00, 0xAA, 0x00, 0x4B, 0xB8, 0x51],
);
const IID_IVIEWOBJECT: Guid = Guid::new(0x0000_010D, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IVIEWOBJECT2: Guid = Guid::new(0x0000_0127, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const IID_IPROVIDECLASSINFO: Guid = Guid::new(
    0xB196_B283,
    0xBAB4,
    0x101A,
    [0xB6, 0x9C, 0x00, 0xAA, 0x00, 0x34, 0x1D, 0x07],
);
const IID_IPROVIDECLASSINFO2: Guid = Guid::new(
    0xA6BC_3AC0,
    0xDBAA,
    0x11CE,
    [0x9D, 0xE3, 0x00, 0xAA, 0x00, 0x4B, 0xB8, 0x51],
);
const IID_ICONNECTIONPOINTCONTAINER: Guid = Guid::new(
    0xB196_B284,
    0xBAB4,
    0x101A,
    [0xB6, 0x9C, 0x00, 0xAA, 0x00, 0x34, 0x1D, 0x07],
);
const IID_ICONNECTIONPOINT: Guid = Guid::new(
    0xB196_B286,
    0xBAB4,
    0x101A,
    [0xB6, 0x9C, 0x00, 0xAA, 0x00, 0x34, 0x1D, 0x07],
);
const DIID_DWEBBROWSEREVENTS2: Guid = Guid::new(
    0x34A7_15A0,
    0x6587,
    0x11D0,
    [0x92, 0x4A, 0x00, 0x20, 0xAF, 0xC7, 0xAC, 0x4D],
);
const DIID_DWEBBROWSEREVENTS: Guid = Guid::new(
    0xEAB2_2AC2,
    0x30C1,
    0x11CF,
    [0xA7, 0xEB, 0x00, 0x00, 0xC0, 0x5B, 0xAE, 0x0B],
);
const IID_IPROPERTYNOTIFYSINK: Guid = Guid::new(
    0x9BFB_BC02,
    0xEFF1,
    0x101A,
    [0x84, 0xED, 0x00, 0xAA, 0x00, 0x34, 0x1D, 0x07],
);

// Vtable indices matching `table::VTABLES`.
const V_WEBBROWSER2: usize = 0;
const V_OLEOBJECT: usize = 1;
const V_OLEINPLACEOBJECT: usize = 2;
const V_OLEINPLACEACTIVEOBJECT: usize = 3;
const V_OLECONTROL: usize = 4;
const V_PERSISTSTREAMINIT: usize = 5;
const V_PERSISTSTORAGE: usize = 6;
const V_PERSISTPROPERTYBAG: usize = 7;
const V_VIEWOBJECT2: usize = 8;
const V_PROVIDECLASSINFO2: usize = 9;
const V_CPC: usize = 10;
const V_CP: usize = 11;

// Connection point kinds.
const CP_EVENTS2: u32 = 0;
const CP_EVENTS: u32 = 1;
const CP_PROP: u32 = 2;

const CONNECT_E_NOCONNECTION: u32 = 0x8004_0200;
const CONNECT_E_CANNOTCONNECT: u32 = 0x8004_0202;
const OLE_E_NOCONNECTION: u32 = 0x8004_0004;
const E_FAIL: u32 = 0x8000_4005;
const DISP_E_UNKNOWNNAME: u32 = 0x8002_0006;
const DISP_E_MEMBERNOTFOUND: u32 = 0x8002_0003;

const OLEMISC_RECOMPOSEONRESIZE: u32 = 0x0000_0001;
const OLEMISC_CANTLINKINSIDE: u32 = 0x0000_0010;
const OLEMISC_INSIDEOUT: u32 = 0x0000_0080;
const OLEMISC_ACTIVATEWHENVISIBLE: u32 = 0x0000_0100;
const OLEMISC_SETCLIENTSITEFIRST: u32 = 0x0002_0000;

const OLEIVERB_PRIMARY: i32 = 0;
const OLEIVERB_SHOW: i32 = -1;
const OLEIVERB_UIACTIVATE: i32 = -4;
const OLEIVERB_INPLACEACTIVATE: i32 = -5;
const OLEIVERB_HIDE: i32 = -3;

const VARIANT_TRUE: u16 = 0xFFFF;
const VARIANT_FALSE: u16 = 0;
const VT_BSTR: u16 = 8;
const VT_DISPATCH: u16 = 9;
const VT_VARIANT: u16 = 12;
const VT_BYREF: u16 = 0x4000;

// Task kinds for `task::SHDOCVW`.
const K_ACTIVATE: u32 = 1;
const K_MOVE: u32 = 2;
const K_DEACTIVATE: u32 = 3;
const K_PAINT: u32 = 4;
const K_SCROLL_UPDATE: u32 = 5;
const K_RELEASE_LIST: u32 = 6;
const K_NAV_EVENTS: u32 = 7;
const K_ADVISE: u32 = 8;

const MAX_HISTORY: usize = 64;

// Scratch offsets (256 bytes).
const S_BUF: u32 = 0;
const S_CLASS: u32 = 64;
const S_PAINT: u32 = 128;

// Window messages.
const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETCURSOR: u32 = 0x0020;
const WM_KEYDOWN: u32 = 0x0100;
const WM_HSCROLL: u32 = 0x0114;
const WM_VSCROLL: u32 = 0x0115;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_MOUSEWHEEL: u32 = 0x020A;
const HTCLIENT: u32 = 1;
const IDC_HAND: u32 = 32649;
const SB_HORZ: u32 = 0;
const SB_VERT: u32 = 1;
const SIF_RANGE: u32 = 0x0001;
const SIF_PAGE: u32 = 0x0002;
const SIF_POS: u32 = 0x0004;
const SIF_ALL: u32 = SIF_RANGE | SIF_PAGE | SIF_POS;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const WS_VSCROLL: u32 = 0x0020_0000;
const WS_HSCROLL: u32 = 0x0010_0000;
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
const SW_SHOW: u32 = 5;
const SW_HIDE: u32 = 0;

const VK_BACK: u32 = 0x08;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;

const CLASS_NAME: &[u8] = b"RustDosWebBrowser\0";

pub static CLASSES: &[com::Class] = &[
    com::Class {
        clsid: CLSID_WEBBROWSER,
        dll: "SHDOCVW.DLL",
        name: "Microsoft Web Browser",
        create: create_browser_v2,
    },
    com::Class {
        clsid: CLSID_WEBBROWSER_V1,
        dll: "SHDOCVW.DLL",
        name: "Microsoft Web Browser Version 1",
        create: create_browser_v1,
    },
];

/// Per-process SHDOCVW state.
#[derive(Clone, Debug, Default)]
pub(super) struct State {
    browsers: Vec<Option<WebBrowser>>,
    class_registered: bool,
}

crate::state_fields!(State {
    browsers,
    class_registered
});

/// One WebBrowser ActiveX control instance.
#[derive(Clone, Debug, Default)]
struct WebBrowser {
    v1: bool,
    refs: u32,
    ifaces: [u32; 11],
    cp_ifaces: [u32; 3],
    client_site: u32,
    in_place_site: u32,
    hwnd: u32,
    parent_hwnd: u32,
    rect_left: i32,
    rect_top: i32,
    rect_right: i32,
    rect_bottom: i32,
    extent_cx: i32,
    extent_cy: i32,
    url: String,
    title: String,
    history: Vec<String>,
    history_pos: usize,
    ready_state: u32,
    visible: bool,
    silent: bool,
    offline: bool,
    register_as_browser: bool,
    register_as_drop_target: bool,
    theater_mode: bool,
    address_bar: bool,
    menu_bar: bool,
    status_bar: bool,
    tool_bar: i32,
    full_screen: bool,
    resizable: bool,
    scroll_x: i32,
    scroll_y: i32,
    sinks_events2: Vec<u32>,
    sinks_events: Vec<u32>,
    sinks_prop: Vec<u32>,
    ole_advise_sinks: Vec<u32>,
    view_advise_sink: u32,
    view_advise_aspects: u32,
    view_advise_advf: u32,
    /// Owned GDI HFONT handles persisted so save-state reload can free them.
    owned_fonts: Vec<u32>,
    // Non-saved caches rebuilt lazily on paint.
    doc: Option<html::Document>,
    layout: Option<render::Layout>,
    layout_width: i32,
    images: HashMap<String, render::DecodedImage>,
    fonts: HashMap<render::FontSpec, u32>,
    last_vscroll: Option<(i32, i32, i32)>,
    last_hscroll: Option<(i32, i32, i32)>,
}

crate::state_fields!(WebBrowser {
    v1,
    refs,
    ifaces,
    cp_ifaces,
    client_site,
    in_place_site,
    hwnd,
    parent_hwnd,
    rect_left,
    rect_top,
    rect_right,
    rect_bottom,
    extent_cx,
    extent_cy,
    url,
    title,
    history,
    history_pos,
    ready_state,
    visible,
    silent,
    offline,
    register_as_browser,
    register_as_drop_target,
    theater_mode,
    address_bar,
    menu_bar,
    status_bar,
    tool_bar,
    full_screen,
    resizable,
    scroll_x,
    scroll_y,
    sinks_events2,
    sinks_events,
    sinks_prop,
    ole_advise_sinks,
    view_advise_sink,
    view_advise_aspects,
    view_advise_advf,
    owned_fonts
} skip {
    doc,
    layout,
    layout_width,
    images,
    fonts,
    last_vscroll,
    last_hscroll
});

fn dll() -> usize {
    stubs::find_dll(DLL.name).expect("SHDOCVW is a built-in DLL")
}

fn state(cpu: &mut Cpu) -> &mut State {
    &mut super::process(cpu).shdocvw.0
}

fn browser(cpu: &mut Cpu, id: usize) -> Option<&mut WebBrowser> {
    state(cpu).browsers.get_mut(id)?.as_mut()
}

fn lookup(cpu: &mut Cpu, this: u32) -> Option<usize> {
    let (v, id) = com::interface_of(cpu, dll(), this)?;
    if v >= V_CP {
        return None;
    }
    let slot = (id as usize).checked_sub(1)?;
    state(cpu).browsers.get(slot)?.as_ref()?;
    Some(slot)
}

fn writable(cpu: &mut Cpu, at: u32, size: usize) -> bool {
    at != 0 && cpu.bus.guest_probe(at, size, true)
}

fn user32_fn(_cpu: &Cpu, name: &str) -> u32 {
    let idx = stubs::find_dll("USER32.DLL").expect("USER32 is a built-in DLL");
    let api = stubs::DLLS[idx]
        .apis
        .iter()
        .position(|a| a.name == name)
        .expect("USER32 API");
    stubs::stub_address(idx, api)
}

fn shdocvw_fn(name: &str) -> u32 {
    let idx = dll();
    let api = table::APIS
        .iter()
        .position(|a| a.name == name)
        .expect("SHDOCVW API");
    stubs::stub_address(idx, api)
}

fn alloc_bstr(cpu: &mut Cpu, s: &str) -> u32 {
    oleaut32::new_bstr(cpu, s)
}

fn read_bstr(cpu: &mut Cpu, ptr: u32) -> String {
    if ptr == 0 {
        return String::new();
    }
    oleaut32::variant::bstr_text(cpu, ptr)
}

fn read_variant_string(cpu: &mut Cpu, mut var_ptr: u32) -> Option<String> {
    for _ in 0..4 {
        if var_ptr == 0 || !cpu.bus.guest_probe(var_ptr, 16, false) {
            return None;
        }
        let vt = cpu.bus.guest_read_16(var_ptr);
        let val = cpu.bus.guest_read_32(var_ptr + 8);
        if vt == VT_BSTR {
            return Some(read_bstr(cpu, val));
        }
        if vt == (VT_BYREF | VT_BSTR) {
            if val == 0 || !cpu.bus.guest_probe(val, 4, false) {
                return None;
            }
            let bstr_ptr = cpu.bus.guest_read_32(val);
            return Some(read_bstr(cpu, bstr_ptr));
        }
        if vt == (VT_BYREF | VT_VARIANT) {
            var_ptr = val;
            continue;
        }
        return None;
    }
    None
}

/// Map an IID to its vtable index on `WebBrowser`.
fn iid_to_vtable(iid: &Guid) -> Option<usize> {
    if *iid == com::IID_IUNKNOWN
        || *iid == IID_IDISPATCH
        || *iid == IID_IWEBBROWSER
        || *iid == IID_IWEBBROWSERAPP
        || *iid == IID_IWEBBROWSER2
    {
        Some(V_WEBBROWSER2)
    } else if *iid == IID_IOLEOBJECT {
        Some(V_OLEOBJECT)
    } else if *iid == IID_IOLEWINDOW || *iid == IID_IOLEINPLACEOBJECT {
        Some(V_OLEINPLACEOBJECT)
    } else if *iid == IID_IOLEINPLACEACTIVEOBJECT {
        Some(V_OLEINPLACEACTIVEOBJECT)
    } else if *iid == IID_IOLECONTROL {
        Some(V_OLECONTROL)
    } else if *iid == IID_IPERSIST || *iid == IID_IPERSISTSTREAMINIT {
        Some(V_PERSISTSTREAMINIT)
    } else if *iid == IID_IPERSISTSTORAGE {
        Some(V_PERSISTSTORAGE)
    } else if *iid == IID_IPERSISTPROPERTYBAG {
        Some(V_PERSISTPROPERTYBAG)
    } else if *iid == IID_IVIEWOBJECT || *iid == IID_IVIEWOBJECT2 {
        Some(V_VIEWOBJECT2)
    } else if *iid == IID_IPROVIDECLASSINFO || *iid == IID_IPROVIDECLASSINFO2 {
        Some(V_PROVIDECLASSINFO2)
    } else if *iid == IID_ICONNECTIONPOINTCONTAINER {
        Some(V_CPC)
    } else {
        None
    }
}

fn iface_for(cpu: &mut Cpu, slot: usize, vtable: usize) -> Option<u32> {
    let existing = browser(cpu, slot)?.ifaces[vtable];
    if existing != 0 {
        return Some(existing);
    }
    let ptr = com::new_interface(cpu, dll(), vtable, (slot + 1) as u32, 0)?;
    if let Some(b) = browser(cpu, slot) {
        b.ifaces[vtable] = ptr;
    }
    Some(ptr)
}

fn create_browser_v2(cpu: &mut Cpu, iid: &Guid, out: u32) -> u32 {
    create_browser(cpu, iid, out, false)
}

fn create_browser_v1(cpu: &mut Cpu, iid: &Guid, out: u32) -> u32 {
    create_browser(cpu, iid, out, true)
}

fn create_browser(cpu: &mut Cpu, iid: &Guid, out: u32, v1: bool) -> u32 {
    if !super::version::is_98(cpu) {
        return com::REGDB_E_CLASSNOTREG;
    }
    if !writable(cpu, out, 4) {
        return E_POINTER;
    }
    cpu.bus.guest_write_32(out, 0);
    let Some(vt) = iid_to_vtable(iid) else {
        return E_NOINTERFACE;
    };
    // Initial properties match Windows 98 SE (fixtures/probe-webbrowser).
    let b = WebBrowser {
        v1,
        refs: 1,
        visible: true,
        address_bar: true,
        menu_bar: true,
        status_bar: true,
        tool_bar: -1,
        resizable: true,
        extent_cx: 1323,
        extent_cy: 529,
        ..WebBrowser::default()
    };
    let list = &mut state(cpu).browsers;
    let slot = list.iter().position(Option::is_none).unwrap_or(list.len());
    if slot == list.len() {
        list.push(Some(b));
    } else {
        list[slot] = Some(b);
    }
    let Some(ptr) = iface_for(cpu, slot, vt) else {
        state(cpu).browsers[slot] = None;
        return E_OUTOFMEMORY;
    };
    cpu.bus.guest_write_32(out, ptr);
    S_OK
}

// --- DLL exports ---

fn com_get_class_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(ole32::dll_get_class_object(cpu, DLL.name, args))
}

fn dll_can_unload_now(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let live = state(cpu).browsers.iter().any(Option::is_some);
    Some(if live { S_FALSE } else { S_OK })
}

fn dll_get_version(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if !writable(cpu, at, 20) || cpu.bus.guest_read_32(at) < 20 {
        return Some(E_INVALIDARG);
    }
    // IE 5.00.2614.3500 (Windows 98 SE).
    cpu.bus.guest_write_32(at + 4, 5);
    cpu.bus.guest_write_32(at + 8, 0);
    cpu.bus.guest_write_32(at + 12, 2614);
    cpu.bus.guest_write_32(at + 16, 1); // DLLVER_PLATFORM_WINDOWS
    Some(S_OK)
}

// --- IUnknown ---

fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let out = args[2];
    if !writable(cpu, out, 4) {
        return Some(E_POINTER);
    }
    cpu.bus.guest_write_32(out, 0);
    let Some(iid) = Guid::read(cpu, args[1]) else {
        return Some(E_INVALIDARG);
    };
    let Some(vt) = iid_to_vtable(&iid) else {
        return Some(E_NOINTERFACE);
    };
    let Some(ptr) = iface_for(cpu, slot, vt) else {
        return Some(E_OUTOFMEMORY);
    };
    if let Some(b) = browser(cpu, slot) {
        b.refs += 1;
    }
    cpu.bus.guest_write_32(out, ptr);
    Some(S_OK)
}

fn add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(0);
    };
    let b = browser(cpu, slot)?;
    b.refs += 1;
    Some(b.refs)
}

fn release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(0);
    };
    release_slot(cpu, slot)
}

fn release_slot(cpu: &mut Cpu, slot: usize) -> Option<u32> {
    let refs = {
        let Some(b) = browser(cpu, slot) else {
            return Some(0);
        };
        b.refs = b.refs.saturating_sub(1);
        b.refs
    };
    if refs > 0 {
        return Some(refs);
    }
    let Some(b) = state(cpu).browsers[slot].take() else {
        return Some(0);
    };
    for &p in &b.ifaces {
        if p != 0 {
            com::free_interface(cpu, p);
        }
    }
    for &p in &b.cp_ifaces {
        if p != 0 {
            com::free_interface(cpu, p);
        }
    }
    for &fh in &b.owned_fonts {
        if fh != 0 {
            gdi32::delete_object(cpu, &[fh]);
        }
    }
    let mut to_release = Vec::new();
    for p in [b.client_site, b.in_place_site, b.view_advise_sink] {
        if p != 0 {
            to_release.push(p);
        }
    }
    for list in [
        &b.sinks_events2,
        &b.sinks_events,
        &b.sinks_prop,
        &b.ole_advise_sinks,
    ] {
        for &p in list {
            if p != 0 {
                to_release.push(p);
            }
        }
    }
    if b.hwnd == 0 && to_release.is_empty() {
        return Some(0);
    }
    let mut vars = vec![K_RELEASE_LIST, b.hwnd, 0];
    vars.extend(to_release);
    task::start(cpu, task::SHDOCVW, vars, 0)
}

// --- IDispatch ---

fn dispatch_get_type_info_count(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    cpu.bus.guest_write_32(args[1], 0);
    Some(S_OK)
}

fn dispatch_get_type_info(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(E_NOTIMPL)
}

fn dispatch_get_ids_of_names(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(DISP_E_UNKNOWNNAME)
}

fn dispatch_invoke(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(DISP_E_MEMBERNOTFOUND)
}

// --- IWebBrowser / IWebBrowserApp / IWebBrowser2 ---

fn wb_noop_ok(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}

fn wb_notimpl(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(E_NOTIMPL)
}

fn wb_go_back(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let target = {
        let Some(b) = browser(cpu, slot) else {
            return Some(E_FAIL);
        };
        if b.history_pos == 0 {
            return Some(E_FAIL);
        }
        b.history_pos -= 1;
        b.history.get(b.history_pos).cloned()
    };
    if let Some(url) = target {
        return navigate_to(cpu, slot, &url, false);
    }
    Some(E_FAIL)
}

fn wb_go_forward(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let target = {
        let Some(b) = browser(cpu, slot) else {
            return Some(E_FAIL);
        };
        if b.history_pos + 1 >= b.history.len() {
            return Some(E_FAIL);
        }
        b.history_pos += 1;
        b.history.get(b.history_pos).cloned()
    };
    if let Some(url) = target {
        return navigate_to(cpu, slot, &url, false);
    }
    Some(E_FAIL)
}

fn wb_go_home(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    navigate_to(cpu, slot, "about:blank", true)
}

fn wb_go_search(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    navigate_to(cpu, slot, "about:blank", true)
}

fn wb_navigate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let url = read_bstr(cpu, args[1]);
    navigate_to(cpu, slot, &url, true)
}

fn wb_navigate2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let url = read_variant_string(cpu, args[1]).unwrap_or_default();
    navigate_to(cpu, slot, &url, true)
}

fn wb_refresh(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let url = browser(cpu, slot)
        .map(|b| b.url.clone())
        .unwrap_or_default();
    if url.is_empty() {
        return Some(S_OK);
    }
    navigate_to(cpu, slot, &url, false)
}

fn wb_refresh2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    wb_refresh(cpu, args)
}

fn wb_stop(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}

fn wb_get_self(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let Some(ptr) = iface_for(cpu, slot, V_WEBBROWSER2) else {
        return Some(E_OUTOFMEMORY);
    };
    if let Some(b) = browser(cpu, slot) {
        b.refs += 1;
    }
    cpu.bus.guest_write_32(args[1], ptr);
    Some(S_OK)
}

fn wb_get_null_disp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    cpu.bus.guest_write_32(args[1], 0);
    Some(S_OK)
}

fn wb_get_false(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !writable(cpu, args[1], 2) {
        return Some(E_POINTER);
    }
    cpu.bus.guest_write_16(args[1], VARIANT_FALSE);
    Some(S_OK)
}

fn wb_get_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    if browser(cpu, slot).is_none_or(|b| b.ready_state == 0) {
        cpu.bus.guest_write_32(args[1], 0);
        return Some(E_FAIL);
    }
    let s = alloc_bstr(cpu, "HTML Document");
    if s == 0 {
        return Some(E_OUTOFMEMORY);
    }
    cpu.bus.guest_write_32(args[1], s);
    Some(S_OK)
}

fn wb_get_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let s = alloc_bstr(cpu, "Microsoft Web Browser Control");
    if s == 0 {
        return Some(E_OUTOFMEMORY);
    }
    cpu.bus.guest_write_32(args[1], s);
    Some(S_OK)
}

fn wb_get_empty_bstr(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let s = alloc_bstr(cpu, "");
    if s == 0 {
        return Some(E_OUTOFMEMORY);
    }
    cpu.bus.guest_write_32(args[1], s);
    Some(S_OK)
}

fn wb_get_left(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let v = browser(cpu, slot).map_or(0, |b| b.rect_left);
    cpu.bus.guest_write_32(args[1], v as u32);
    Some(S_OK)
}

fn wb_put_left(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let move_args = browser(cpu, slot).and_then(|b| {
        let w = (b.rect_right - b.rect_left).max(0);
        let h = (b.rect_bottom - b.rect_top).max(0);
        b.rect_left = args[1] as i32;
        b.rect_right = b.rect_left + w;
        (b.hwnd != 0).then_some((b.hwnd, b.visible, b.rect_left, b.rect_top, w, h))
    });
    if let Some((hwnd, vis, l, top, w, h)) = move_args {
        let show = if vis { SW_SHOW } else { SW_HIDE };
        return task::start(
            cpu,
            task::SHDOCVW,
            vec![
                K_MOVE, hwnd, show, 1, l as u32, top as u32, w as u32, h as u32,
            ],
            0,
        );
    }
    Some(S_OK)
}

fn wb_get_top(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let v = browser(cpu, slot).map_or(0, |b| b.rect_top);
    cpu.bus.guest_write_32(args[1], v as u32);
    Some(S_OK)
}

fn wb_put_top(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let move_args = browser(cpu, slot).and_then(|b| {
        let w = (b.rect_right - b.rect_left).max(0);
        let h = (b.rect_bottom - b.rect_top).max(0);
        b.rect_top = args[1] as i32;
        b.rect_bottom = b.rect_top + h;
        (b.hwnd != 0).then_some((b.hwnd, b.visible, b.rect_left, b.rect_top, w, h))
    });
    if let Some((hwnd, vis, l, top, w, h)) = move_args {
        let show = if vis { SW_SHOW } else { SW_HIDE };
        return task::start(
            cpu,
            task::SHDOCVW,
            vec![
                K_MOVE, hwnd, show, 1, l as u32, top as u32, w as u32, h as u32,
            ],
            0,
        );
    }
    Some(S_OK)
}

fn wb_get_width(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let v = browser(cpu, slot).map_or(0, |b| (b.rect_right - b.rect_left).max(0));
    cpu.bus.guest_write_32(args[1], v as u32);
    Some(S_OK)
}

fn wb_put_width(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let move_args = browser(cpu, slot).and_then(|b| {
        let w = (args[1] as i32).max(0);
        let h = (b.rect_bottom - b.rect_top).max(0);
        b.rect_right = b.rect_left + w;
        (b.hwnd != 0).then_some((b.hwnd, b.visible, b.rect_left, b.rect_top, w, h))
    });
    if let Some((hwnd, vis, l, top, w, h)) = move_args {
        let show = if vis { SW_SHOW } else { SW_HIDE };
        return task::start(
            cpu,
            task::SHDOCVW,
            vec![
                K_MOVE, hwnd, show, 1, l as u32, top as u32, w as u32, h as u32,
            ],
            0,
        );
    }
    Some(S_OK)
}

fn wb_get_height(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let v = browser(cpu, slot).map_or(0, |b| (b.rect_bottom - b.rect_top).max(0));
    cpu.bus.guest_write_32(args[1], v as u32);
    Some(S_OK)
}

fn wb_put_height(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let move_args = browser(cpu, slot).and_then(|b| {
        let w = (b.rect_right - b.rect_left).max(0);
        let h = (args[1] as i32).max(0);
        b.rect_bottom = b.rect_top + h;
        (b.hwnd != 0).then_some((b.hwnd, b.visible, b.rect_left, b.rect_top, w, h))
    });
    if let Some((hwnd, vis, l, top, w, h)) = move_args {
        let show = if vis { SW_SHOW } else { SW_HIDE };
        return task::start(
            cpu,
            task::SHDOCVW,
            vec![
                K_MOVE, hwnd, show, 1, l as u32, top as u32, w as u32, h as u32,
            ],
            0,
        );
    }
    Some(S_OK)
}

fn wb_get_location_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let title = browser(cpu, slot)
        .map(|b| {
            if !b.title.is_empty() {
                b.title.clone()
            } else {
                b.url.clone()
            }
        })
        .unwrap_or_default();
    let s = alloc_bstr(cpu, &title);
    if s == 0 {
        return Some(E_OUTOFMEMORY);
    }
    cpu.bus.guest_write_32(args[1], s);
    Some(S_OK)
}

fn wb_get_location_url(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let url = browser(cpu, slot)
        .map(|b| b.url.clone())
        .unwrap_or_default();
    let s = alloc_bstr(cpu, &url);
    if s == 0 {
        return Some(E_OUTOFMEMORY);
    }
    cpu.bus.guest_write_32(args[1], s);
    // Windows 98 SE returns S_FALSE when LocationURL is empty.
    Some(if url.is_empty() { S_FALSE } else { S_OK })
}

fn wb_get_busy(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 2) {
        return Some(E_POINTER);
    }
    cpu.bus.guest_write_16(args[1], VARIANT_FALSE);
    if browser(cpu, slot).is_none_or(|b| b.ready_state == 0) {
        return Some(E_FAIL);
    }
    Some(S_OK)
}

fn wb_quit(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    // WebBrowser ActiveX control returns E_FAIL for Quit (probe-webbrowser).
    Some(E_FAIL)
}

fn wb_get_property(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !writable(cpu, args[2], 16) {
        return Some(E_POINTER);
    }
    cpu.bus.guest_fill(args[2], 16, 0);
    Some(S_OK)
}

fn wb_get_hwnd(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    // WebBrowser ActiveX control returns E_FAIL for get_HWND (probe-webbrowser).
    cpu.bus.guest_write_32(args[1], 0);
    Some(E_FAIL)
}

fn get_vbool(cpu: &mut Cpu, args: &[u32], f: impl FnOnce(&WebBrowser) -> bool) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 2) {
        return Some(E_POINTER);
    }
    let v = browser(cpu, slot).is_some_and(|b| f(b));
    cpu.bus
        .guest_write_16(args[1], if v { VARIANT_TRUE } else { VARIANT_FALSE });
    Some(S_OK)
}

fn put_vbool(cpu: &mut Cpu, args: &[u32], f: impl FnOnce(&mut WebBrowser, bool)) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if let Some(b) = browser(cpu, slot) {
        f(b, (args[1] as u16) != 0);
    }
    Some(S_OK)
}

fn wb_get_visible(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.visible)
}
fn wb_put_visible(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let vis = (args[1] as u16) != 0;
    let hwnd = browser(cpu, slot).map_or(0, |b| {
        b.visible = vis;
        b.hwnd
    });
    if hwnd != 0 {
        let show = if vis { SW_SHOW } else { SW_HIDE };
        return task::start(cpu, task::SHDOCVW, vec![K_MOVE, hwnd, show, 0], 0);
    }
    Some(S_OK)
}
fn wb_get_status_bar(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.status_bar)
}
fn wb_put_status_bar(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_vbool(cpu, args, |b, v| b.status_bar = v)
}
fn wb_get_tool_bar(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let v = browser(cpu, slot).map_or(0, |b| b.tool_bar);
    cpu.bus.guest_write_32(args[1], v as u32);
    Some(S_OK)
}
fn wb_put_tool_bar(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if let Some(b) = browser(cpu, slot) {
        b.tool_bar = args[1] as i32;
    }
    Some(S_OK)
}
fn wb_get_menu_bar(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.menu_bar)
}
fn wb_put_menu_bar(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_vbool(cpu, args, |b, v| b.menu_bar = v)
}
fn wb_get_full_screen(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.full_screen)
}
fn wb_put_full_screen(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_vbool(cpu, args, |b, v| b.full_screen = v)
}
fn wb_get_offline(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.offline)
}
fn wb_put_offline(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_vbool(cpu, args, |b, v| b.offline = v)
}
fn wb_get_silent(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.silent)
}
fn wb_put_silent(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_vbool(cpu, args, |b, v| b.silent = v)
}
fn wb_get_register_as_browser(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.register_as_browser)
}
fn wb_put_register_as_browser(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_vbool(cpu, args, |b, v| b.register_as_browser = v)
}
fn wb_get_register_as_drop_target(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.register_as_drop_target)
}
fn wb_put_register_as_drop_target(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_vbool(cpu, args, |b, v| b.register_as_drop_target = v)
}
fn wb_get_theater_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.theater_mode)
}
fn wb_put_theater_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_vbool(cpu, args, |b, v| b.theater_mode = v)
}
fn wb_get_address_bar(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.address_bar)
}
fn wb_put_address_bar(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_vbool(cpu, args, |b, v| b.address_bar = v)
}
fn wb_get_resizable(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.resizable)
}
fn wb_put_resizable(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_vbool(cpu, args, |b, v| b.resizable = v)
}

fn wb_get_ready_state(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let rs = browser(cpu, slot).map_or(0, |b| b.ready_state);
    cpu.bus.guest_write_32(args[1], rs);
    Some(S_OK)
}

fn wb_query_status_wb(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !writable(cpu, args[2], 4) {
        return Some(E_POINTER);
    }
    cpu.bus.guest_write_32(args[2], 0);
    Some(S_OK)
}

// --- IOleObject ---

fn ole_set_client_site(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let new_site = args[1];
    let (old_site, old_ip) = {
        let Some(b) = browser(cpu, slot) else {
            return Some(E_FAIL);
        };
        let old = b.client_site;
        b.client_site = new_site;
        let ip = if new_site == 0 {
            std::mem::replace(&mut b.in_place_site, 0)
        } else {
            0
        };
        (old, ip)
    };
    let mut calls = Vec::new();
    if new_site != 0
        && let Some(m) = ole32::method(cpu, new_site, 1)
    {
        calls.push(vec![m, new_site]);
    }
    if old_ip != 0
        && let Some(m) = ole32::method(cpu, old_ip, 2)
    {
        calls.push(vec![m, old_ip]);
    }
    if old_site != 0
        && let Some(m) = ole32::method(cpu, old_site, 2)
    {
        calls.push(vec![m, old_site]);
    }
    ole32::call_list(cpu, S_OK, &calls)
}

fn ole_get_client_site(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let site = browser(cpu, slot).map_or(0, |b| b.client_site);
    cpu.bus.guest_write_32(args[1], site);
    if site != 0
        && let Some(m) = ole32::method(cpu, site, 1)
    {
        return ole32::call_list(cpu, S_OK, &[vec![m, site]]);
    }
    Some(S_OK)
}

fn ole_close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let (hwnd, ip) = browser(cpu, slot).map_or((0, 0), |b| {
        (
            std::mem::replace(&mut b.hwnd, 0),
            std::mem::replace(&mut b.in_place_site, 0),
        )
    });
    if hwnd != 0 || ip != 0 {
        return task::start(cpu, task::SHDOCVW, vec![K_DEACTIVATE, hwnd, ip], 0);
    }
    Some(S_OK)
}

fn ole_do_verb(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let verb = args[1] as i32;
    let active_site = args[3];
    let hwnd_parent = args[5];
    let rect_ptr = args[6];

    if verb == OLEIVERB_HIDE {
        let hwnd = browser(cpu, slot).map_or(0, |b| {
            b.visible = false;
            b.hwnd
        });
        if hwnd != 0 {
            return task::start(
                cpu,
                task::SHDOCVW,
                vec![K_MOVE, hwnd, SW_HIDE, 0, 0, 0, 0, 0],
                0,
            );
        }
        return Some(S_OK);
    }

    if !matches!(
        verb,
        OLEIVERB_PRIMARY | OLEIVERB_SHOW | OLEIVERB_UIACTIVATE | OLEIVERB_INPLACEACTIVATE
    ) {
        return Some(S_OK);
    }

    if rect_ptr != 0 && cpu.bus.guest_probe(rect_ptr, 16, false) {
        let r = Rect::read(cpu, rect_ptr);
        if let Some(b) = browser(cpu, slot) {
            b.rect_left = r.left;
            b.rect_top = r.top;
            b.rect_right = r.right;
            b.rect_bottom = r.bottom;
        }
    }
    let site = browser(cpu, slot).map_or(0, |b| {
        if b.client_site != 0 {
            b.client_site
        } else {
            active_site
        }
    });
    let ui_activate = u32::from(verb == OLEIVERB_SHOW || verb == OLEIVERB_UIACTIVATE);
    task::start(
        cpu,
        task::SHDOCVW,
        vec![K_ACTIVATE, slot as u32, site, hwnd_parent, ui_activate, 0],
        256,
    )
}

fn ole_set_extent(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if args[2] == 0 || !cpu.bus.guest_probe(args[2], 8, false) {
        return Some(E_POINTER);
    }
    let cx = cpu.bus.guest_read_32(args[2]) as i32;
    let cy = cpu.bus.guest_read_32(args[2] + 4) as i32;
    if let Some(b) = browser(cpu, slot) {
        b.extent_cx = cx;
        b.extent_cy = cy;
    }
    Some(S_OK)
}

fn ole_get_extent(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[2], 8) {
        return Some(E_POINTER);
    }
    let (cx, cy) = browser(cpu, slot).map_or((8000, 6000), |b| (b.extent_cx, b.extent_cy));
    cpu.bus.guest_write_32(args[2], cx as u32);
    cpu.bus.guest_write_32(args[2] + 4, cy as u32);
    Some(S_OK)
}

fn ole_advise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let sink = args[1];
    let out = args[2];
    if sink == 0 || !writable(cpu, out, 4) {
        return Some(E_POINTER);
    }
    let cookie = {
        let Some(b) = browser(cpu, slot) else {
            return Some(E_FAIL);
        };
        let idx = b
            .ole_advise_sinks
            .iter()
            .position(|&s| s == 0)
            .unwrap_or(b.ole_advise_sinks.len());
        if idx == b.ole_advise_sinks.len() {
            b.ole_advise_sinks.push(sink);
        } else {
            b.ole_advise_sinks[idx] = sink;
        }
        (idx + 1) as u32
    };
    cpu.bus.guest_write_32(out, cookie);
    if sink != 0
        && let Some(m) = ole32::method(cpu, sink, 1)
    {
        return ole32::call_list(cpu, S_OK, &[vec![m, sink]]);
    }
    Some(S_OK)
}

fn ole_unadvise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let Some(idx) = (args[1] as usize).checked_sub(1) else {
        return Some(OLE_E_NOCONNECTION);
    };
    let old = browser(cpu, slot)
        .and_then(|b| b.ole_advise_sinks.get_mut(idx))
        .map(|s| std::mem::replace(s, 0))
        .unwrap_or(0);
    if old == 0 {
        return Some(OLE_E_NOCONNECTION);
    }
    if let Some(m) = ole32::method(cpu, old, 2) {
        return ole32::call_list(cpu, S_OK, &[vec![m, old]]);
    }
    Some(S_OK)
}

fn ole_get_misc_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !writable(cpu, args[2], 4) {
        return Some(E_POINTER);
    }
    let flags = OLEMISC_RECOMPOSEONRESIZE
        | OLEMISC_CANTLINKINSIDE
        | OLEMISC_INSIDEOUT
        | OLEMISC_ACTIVATEWHENVISIBLE
        | OLEMISC_SETCLIENTSITEFIRST;
    cpu.bus.guest_write_32(args[2], flags);
    Some(S_OK)
}

// --- IOleWindow / IOleInPlaceObject / IOleInPlaceActiveObject ---

fn inplace_get_window(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let hwnd = browser(cpu, slot).map_or(0, |b| b.hwnd);
    cpu.bus.guest_write_32(args[1], hwnd);
    Some(if hwnd != 0 { S_OK } else { E_FAIL })
}

fn inplace_deactivate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    ole_close(cpu, args)
}

fn inplace_set_object_rects(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if args[1] == 0 || !cpu.bus.guest_probe(args[1], 16, false) {
        return Some(E_POINTER);
    }
    let r = Rect::read(cpu, args[1]);
    let (hwnd, vis) = {
        let Some(b) = browser(cpu, slot) else {
            return Some(E_FAIL);
        };
        b.rect_left = r.left;
        b.rect_top = r.top;
        b.rect_right = r.right;
        b.rect_bottom = r.bottom;
        (b.hwnd, b.visible)
    };
    if hwnd != 0 {
        let w = (r.right - r.left).max(0) as u32;
        let h = (r.bottom - r.top).max(0) as u32;
        let show = if vis { SW_SHOW } else { SW_HIDE };
        return task::start(
            cpu,
            task::SHDOCVW,
            vec![K_MOVE, hwnd, show, 1, r.left as u32, r.top as u32, w, h],
            0,
        );
    }
    Some(S_OK)
}

fn inplace_translate_accel(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_FALSE)
}

// --- IOleControl ---

fn olectrl_get_control_info(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    // Windows 98 SE WebBrowser returns E_NOTIMPL (fixtures/probe-webbrowser).
    Some(E_NOTIMPL)
}

// --- IPersist* ---

fn persist_get_class_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let clsid = lookup(cpu, args[0])
        .and_then(|s| browser(cpu, s))
        .map_or(CLSID_WEBBROWSER, |b| {
            if b.v1 {
                CLSID_WEBBROWSER_V1
            } else {
                CLSID_WEBBROWSER
            }
        });
    if !clsid.write(cpu, args[1]) {
        return Some(E_POINTER);
    }
    Some(S_OK)
}

fn persist_is_dirty(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_FALSE)
}

fn persist_get_size_max(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !writable(cpu, args[1], 8) {
        return Some(E_POINTER);
    }
    cpu.bus.guest_write_32(args[1], 0);
    cpu.bus.guest_write_32(args[1] + 4, 0);
    Some(S_OK)
}

// --- IViewObject2 ---

fn view_set_advise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let new_sink = args[3];
    let old_sink = {
        let Some(b) = browser(cpu, slot) else {
            return Some(E_FAIL);
        };
        b.view_advise_aspects = args[1];
        b.view_advise_advf = args[2];
        std::mem::replace(&mut b.view_advise_sink, new_sink)
    };
    let mut calls = Vec::new();
    if new_sink != 0
        && let Some(m) = ole32::method(cpu, new_sink, 1)
    {
        calls.push(vec![m, new_sink]);
    }
    if old_sink != 0
        && let Some(m) = ole32::method(cpu, old_sink, 2)
    {
        calls.push(vec![m, old_sink]);
    }
    ole32::call_list(cpu, S_OK, &calls)
}

fn view_get_advise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let (aspects, advf, sink) = browser(cpu, slot).map_or((0, 0, 0), |b| {
        (
            b.view_advise_aspects,
            b.view_advise_advf,
            b.view_advise_sink,
        )
    });
    if writable(cpu, args[1], 4) {
        cpu.bus.guest_write_32(args[1], aspects);
    }
    if writable(cpu, args[2], 4) {
        cpu.bus.guest_write_32(args[2], advf);
    }
    let wrote_sink = writable(cpu, args[3], 4);
    if wrote_sink {
        cpu.bus.guest_write_32(args[3], sink);
    }
    if sink != 0
        && wrote_sink
        && let Some(m) = ole32::method(cpu, sink, 1)
    {
        return ole32::call_list(cpu, S_OK, &[vec![m, sink]]);
    }
    Some(S_OK)
}

fn view_get_extent(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[4], 8) {
        return Some(E_POINTER);
    }
    let (cx, cy) = browser(cpu, slot).map_or((8000, 6000), |b| (b.extent_cx, b.extent_cy));
    cpu.bus.guest_write_32(args[4], cx as u32);
    cpu.bus.guest_write_32(args[4] + 4, cy as u32);
    Some(S_OK)
}

// --- IProvideClassInfo2 ---

fn provide_ci_get_guid(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // GUIDKIND_DEFAULT_SOURCE_DISP_IID == 1.
    if args[1] != 1 {
        return Some(E_INVALIDARG);
    }
    let guid =
        lookup(cpu, args[0])
            .and_then(|s| browser(cpu, s))
            .map_or(DIID_DWEBBROWSEREVENTS2, |b| {
                if b.v1 {
                    DIID_DWEBBROWSEREVENTS
                } else {
                    DIID_DWEBBROWSEREVENTS2
                }
            });
    if !guid.write(cpu, args[2]) {
        return Some(E_POINTER);
    }
    Some(S_OK)
}

// --- IConnectionPointContainer / IConnectionPoint ---

fn cpc_find_connection_point(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let out = args[2];
    if !writable(cpu, out, 4) {
        return Some(E_POINTER);
    }
    cpu.bus.guest_write_32(out, 0);
    let Some(iid) = Guid::read(cpu, args[1]) else {
        return Some(E_INVALIDARG);
    };
    let kind = if iid == DIID_DWEBBROWSEREVENTS2 {
        CP_EVENTS2
    } else if iid == DIID_DWEBBROWSEREVENTS {
        CP_EVENTS
    } else if iid == IID_IPROPERTYNOTIFYSINK {
        CP_PROP
    } else {
        // Windows 98 SE returns E_NOINTERFACE (fixtures/probe-webbrowser).
        return Some(E_NOINTERFACE);
    };
    let existing = browser(cpu, slot).map_or(0, |b| b.cp_ifaces[kind as usize]);
    let cp = if existing != 0 {
        existing
    } else {
        let Some(p) = com::new_interface(cpu, dll(), V_CP, (slot + 1) as u32, 4) else {
            return Some(E_OUTOFMEMORY);
        };
        cpu.bus.guest_write_32(p + com::HEADER, kind);
        if let Some(b) = browser(cpu, slot) {
            b.cp_ifaces[kind as usize] = p;
        }
        p
    };
    if let Some(b) = browser(cpu, slot) {
        b.refs += 1;
    }
    cpu.bus.guest_write_32(out, cp);
    Some(S_OK)
}

fn cp_lookup(cpu: &mut Cpu, this: u32) -> Option<(usize, u32)> {
    let (v, id) = com::interface_of(cpu, dll(), this)?;
    if v != V_CP {
        return None;
    }
    let slot = (id as usize).checked_sub(1)?;
    state(cpu).browsers.get(slot)?.as_ref()?;
    let kind = cpu.bus.guest_read_32(this + com::HEADER);
    Some((slot, kind))
}

fn cp_query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((slot, _)) = cp_lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let out = args[2];
    if !writable(cpu, out, 4) {
        return Some(E_POINTER);
    }
    cpu.bus.guest_write_32(out, 0);
    let Some(iid) = Guid::read(cpu, args[1]) else {
        return Some(E_INVALIDARG);
    };
    if iid == com::IID_IUNKNOWN || iid == IID_ICONNECTIONPOINT {
        if let Some(b) = browser(cpu, slot) {
            b.refs += 1;
        }
        cpu.bus.guest_write_32(out, args[0]);
        return Some(S_OK);
    }
    Some(E_NOINTERFACE)
}

fn cp_add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((slot, _)) = cp_lookup(cpu, args[0]) else {
        return Some(0);
    };
    let b = browser(cpu, slot)?;
    b.refs += 1;
    Some(b.refs)
}

fn cp_release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((slot, _)) = cp_lookup(cpu, args[0]) else {
        return Some(0);
    };
    release_slot(cpu, slot)
}

fn cp_get_connection_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((_, kind)) = cp_lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let iid = match kind {
        CP_EVENTS2 => DIID_DWEBBROWSEREVENTS2,
        CP_EVENTS => DIID_DWEBBROWSEREVENTS,
        _ => IID_IPROPERTYNOTIFYSINK,
    };
    if !iid.write(cpu, args[1]) {
        return Some(E_POINTER);
    }
    Some(S_OK)
}

fn cp_get_container(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((slot, _)) = cp_lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let Some(ptr) = iface_for(cpu, slot, V_CPC) else {
        return Some(E_OUTOFMEMORY);
    };
    if let Some(b) = browser(cpu, slot) {
        b.refs += 1;
    }
    cpu.bus.guest_write_32(args[1], ptr);
    Some(S_OK)
}

fn cp_advise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((slot, kind)) = cp_lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let sink = args[1];
    let out = args[2];
    if sink == 0 || !writable(cpu, out, 4) {
        return Some(E_POINTER);
    }
    cpu.bus.guest_write_32(out, 0);
    task::start(
        cpu,
        task::SHDOCVW,
        vec![K_ADVISE, slot as u32, kind, sink, out],
        64,
    )
}

fn cp_unadvise(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((slot, kind)) = cp_lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let Some(idx) = (args[1] as usize).checked_sub(1) else {
        return Some(CONNECT_E_NOCONNECTION);
    };
    let old = browser(cpu, slot)
        .and_then(|b| {
            let list = match kind {
                CP_EVENTS2 => &mut b.sinks_events2,
                CP_EVENTS => &mut b.sinks_events,
                _ => &mut b.sinks_prop,
            };
            list.get_mut(idx)
        })
        .map(|s| std::mem::replace(s, 0))
        .unwrap_or(0);
    if old == 0 {
        return Some(CONNECT_E_NOCONNECTION);
    }
    if let Some(m) = ole32::method(cpu, old, 2) {
        return ole32::call_list(cpu, S_OK, &[vec![m, old]]);
    }
    Some(S_OK)
}

// --- Navigation & Document loading ---

fn navigate_to(cpu: &mut Cpu, slot: usize, raw_url: &str, push_history: bool) -> Option<u32> {
    let base_url = browser(cpu, slot)
        .map(|b| b.url.clone())
        .unwrap_or_default();
    let resolved = resolve_url(&base_url, raw_url);
    if resolved.to_ascii_lowercase().starts_with("javascript:") {
        return Some(S_OK);
    }
    load_document(cpu, slot, &resolved);

    let (hwnd, sinks) = {
        let Some(b) = browser(cpu, slot) else {
            return Some(S_OK);
        };
        if push_history {
            if !b.history.is_empty() && b.history_pos + 1 < b.history.len() {
                b.history.truncate(b.history_pos + 1);
            }
            if b.history.last().map(String::as_str) != Some(resolved.as_str()) {
                b.history.push(resolved.clone());
                if b.history.len() > MAX_HISTORY {
                    let drop = b.history.len() - MAX_HISTORY;
                    b.history.drain(0..drop);
                }
                b.history_pos = b.history.len() - 1;
            }
        }
        b.url = resolved;
        b.ready_state = 4; // READYSTATE_COMPLETE
        b.scroll_x = 0;
        b.scroll_y = 0;
        b.layout = None;
        b.layout_width = 0;
        b.last_vscroll = None;
        b.last_hscroll = None;
        let sinks: Vec<u32> = b
            .sinks_events2
            .iter()
            .copied()
            .filter(|&s| s != 0)
            .collect();
        (b.hwnd, sinks)
    };

    if hwnd == 0 && sinks.is_empty() {
        return Some(S_OK);
    }
    let mut vars = vec![K_NAV_EVENTS, slot as u32, hwnd, 0, 0];
    vars.extend(sinks);
    task::start(cpu, task::SHDOCVW, vars, 256)
}

fn load_document(cpu: &mut Cpu, slot: usize, url: &str) {
    let lower = url.to_ascii_lowercase();
    let (doc, base_dir) = if url.is_empty() || lower == "about:blank" {
        (
            html::Document {
                body_bgcolor: html::rgb(255, 255, 255),
                text_color: html::rgb(0, 0, 0),
                link_color: html::rgb(0, 0, 238),
                link_underline: true,
                ..html::Document::default()
            },
            None,
        )
    } else if lower.starts_with("javascript:") {
        return;
    } else if lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("ftp:")
        || lower.starts_with("mailto:")
    {
        let page = format!(
            concat!(
                "<html><head><title>Offline</title></head>",
                "<body bgcolor=\"#ffffff\" text=\"#000000\">",
                "<font face=\"Arial\" size=\"3\"><b>Page unavailable offline</b></font><br><br>",
                "<font face=\"Arial\" size=\"2\">The requested network address is not reachable ",
                "in offline mode:<br><br>{}</font></body></html>",
            ),
            escape_html(url)
        );
        (html::parse(&page, |_| None), None)
    } else {
        let win_path = url_to_win_path(url);
        let dir = parent_dir(&win_path);
        match super::kernel32::files::read_whole(cpu, &win_path) {
            Ok(bytes) => {
                let text = html::decode_bytes(&bytes);
                let doc = html::parse(&text, |src| {
                    let script_path = resolve_local_path(&dir, src);
                    super::kernel32::files::read_whole(cpu, &script_path)
                        .ok()
                        .map(|b| html::decode_bytes(&b))
                });
                (doc, Some(dir))
            }
            Err(_) => {
                let page = format!(
                    "<html><body bgcolor=\"#ffffff\"><font face=\"Arial\" size=\"2\">\
                     Cannot open: {}</font></body></html>",
                    escape_html(&win_path)
                );
                (html::parse(&page, |_| None), None)
            }
        }
    };

    // Preload all referenced images in deterministic document order.
    let mut images = HashMap::new();
    if let Some(dir) = base_dir {
        let mut refs = Vec::new();
        if let Some(bg) = &doc.body_background {
            refs.push(bg.clone());
        }
        collect_image_refs(&doc.nodes, &mut refs);
        for src in refs {
            let key = src.to_ascii_lowercase();
            if images.contains_key(&key) {
                continue;
            }
            let img_path = resolve_local_path(&dir, &src);
            if let Ok(bytes) = super::kernel32::files::read_whole(cpu, &img_path)
                && let Some(decoded) = render::decode_image(&bytes)
            {
                images.insert(key, decoded);
            }
        }
    }

    let old_fonts = browser(cpu, slot)
        .map(|b| {
            b.fonts.clear();
            std::mem::take(&mut b.owned_fonts)
        })
        .unwrap_or_default();
    for fh in old_fonts {
        if fh != 0 {
            gdi32::delete_object(cpu, &[fh]);
        }
    }

    if let Some(b) = browser(cpu, slot) {
        b.title = doc.title.clone();
        b.doc = Some(doc);
        b.images = images;
        b.layout = None;
        b.layout_width = 0;
    }
}

fn collect_image_refs(nodes: &[html::Node], out: &mut Vec<String>) {
    for n in nodes {
        if let html::Node::Element(el) = n {
            if el.tag == "img"
                && let Some(src) = el.attr("src")
                && !src.is_empty()
            {
                out.push(src.to_string());
            }
            if let Some(bg) = el.attr("background")
                && !bg.is_empty()
            {
                out.push(bg.to_string());
            }
            collect_image_refs(&el.children, out);
        }
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Resolve `href` relative to `base_url`.
pub(crate) fn resolve_url(base_url: &str, href: &str) -> String {
    let trimmed = href.trim();
    if trimmed.is_empty() {
        return base_url.to_string();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("ftp:")
        || lower.starts_with("about:")
        || lower.starts_with("file:")
        || lower.starts_with("mailto:")
        || lower.starts_with("javascript:")
        || (trimmed.len() >= 2 && trimmed.as_bytes()[1] == b':')
    {
        return trimmed.to_string();
    }
    // Strip `#fragment` from relative local navigation.
    let no_frag = trimmed.split('#').next().unwrap_or(trimmed);
    if no_frag.is_empty() {
        return base_url.to_string();
    }
    let base_win = url_to_win_path(base_url);
    let dir = parent_dir(&base_win);
    resolve_local_path(&dir, no_frag)
}

fn url_to_win_path(url: &str) -> String {
    let no_frag = url.split('#').next().unwrap_or(url);
    let no_query = no_frag.split('?').next().unwrap_or(no_frag);
    let lower = no_query.to_ascii_lowercase();
    let stripped = if lower.starts_with("file:") {
        let rest = no_query[5..].trim_start_matches('/');
        if rest
            .as_bytes()
            .get(..10)
            .is_some_and(|b| b.eq_ignore_ascii_case(b"localhost/"))
        {
            &rest[10..]
        } else {
            rest
        }
    } else {
        no_query
    };
    percent_decode(stripped).replace('/', "\\")
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    html::decode_bytes(&out)
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn parent_dir(path: &str) -> String {
    match path.rfind(['\\', '/']) {
        Some(idx) => path[..idx].to_string(),
        None => String::new(),
    }
}

pub(crate) fn resolve_local_path(base_dir: &str, rel: &str) -> String {
    let rel = rel.trim().split('#').next().unwrap_or("");
    let rel = rel.split('?').next().unwrap_or("");
    let rel = percent_decode(rel);
    if rel.len() >= 2 && rel.as_bytes()[1] == b':' {
        return rel.replace('/', "\\");
    }
    let mut parts: Vec<String> = if rel.starts_with(['/', '\\']) {
        // Root-relative path resolves against the base directory's drive.
        base_dir
            .split(['\\', '/'])
            .next()
            .filter(|s| s.len() == 2 && s.as_bytes()[1] == b':')
            .map(|d| vec![d.to_string()])
            .unwrap_or_default()
    } else if base_dir.is_empty() {
        Vec::new()
    } else {
        base_dir
            .split(['\\', '/'])
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    };
    for seg in rel.split(['\\', '/']) {
        match seg {
            "" | "." => {}
            ".." => {
                if parts.len() > 1 {
                    parts.pop();
                }
            }
            other => parts.push(other.to_string()),
        }
    }
    parts.join("\\")
}

// --- Window procedure ---

fn browser_by_hwnd(cpu: &mut Cpu, hwnd: u32) -> Option<usize> {
    state(cpu)
        .browsers
        .iter()
        .position(|b| b.as_ref().is_some_and(|w| w.hwnd == hwnd))
}

fn client_size(cpu: &mut Cpu, hwnd: u32) -> (i32, i32) {
    super::user32::user(cpu)
        .window(hwnd)
        .map_or((0, 0), |w| (w.client.width(), w.client.height()))
}

fn wnd_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hwnd, msg, wp, lp] = args else {
        return Some(0);
    };
    match msg {
        WM_CREATE => Some(0),
        WM_ERASEBKGND => Some(1),
        WM_DESTROY => {
            if let Some(slot) = browser_by_hwnd(cpu, hwnd)
                && let Some(b) = browser(cpu, slot)
            {
                b.hwnd = 0;
            }
            Some(0)
        }
        WM_PAINT => {
            let Some(slot) = browser_by_hwnd(cpu, hwnd) else {
                return defwnd::def_window_proc(cpu, args);
            };
            task::start(cpu, task::SHDOCVW, vec![K_PAINT, slot as u32, hwnd], 256)
        }
        WM_SIZE => {
            if let Some(slot) = browser_by_hwnd(cpu, hwnd)
                && let Some(b) = browser(cpu, slot)
            {
                b.layout = None;
                b.layout_width = 0;
                b.last_vscroll = None;
                b.last_hscroll = None;
            }
            Some(0)
        }
        WM_VSCROLL => {
            let Some(slot) = browser_by_hwnd(cpu, hwnd) else {
                return Some(0);
            };
            let (_, vh) = client_size(cpu, hwnd);
            let Some(b) = browser(cpu, slot) else {
                return Some(0);
            };
            let max_y = b.layout.as_ref().map_or(0, |l| (l.height - vh).max(0));
            let line = 20;
            let next = match wp & 0xFFFF {
                0 => b.scroll_y - line,
                1 => b.scroll_y + line,
                2 => b.scroll_y - vh.max(line),
                3 => b.scroll_y + vh.max(line),
                4 | 5 => (wp >> 16) as u16 as i32,
                6 => 0,
                7 => max_y,
                _ => b.scroll_y,
            }
            .clamp(0, max_y);
            b.scroll_y = next;
            task::start(
                cpu,
                task::SHDOCVW,
                vec![K_SCROLL_UPDATE, slot as u32, hwnd, 1],
                128,
            )
        }
        WM_HSCROLL => {
            let Some(slot) = browser_by_hwnd(cpu, hwnd) else {
                return Some(0);
            };
            let (vw, _) = client_size(cpu, hwnd);
            let Some(b) = browser(cpu, slot) else {
                return Some(0);
            };
            let max_x = b.layout.as_ref().map_or(0, |l| (l.width - vw).max(0));
            let line = 20;
            let next = match wp & 0xFFFF {
                0 => b.scroll_x - line,
                1 => b.scroll_x + line,
                2 => b.scroll_x - vw.max(line),
                3 => b.scroll_x + vw.max(line),
                4 | 5 => (wp >> 16) as u16 as i32,
                6 => 0,
                7 => max_x,
                _ => b.scroll_x,
            }
            .clamp(0, max_x);
            b.scroll_x = next;
            task::start(
                cpu,
                task::SHDOCVW,
                vec![K_SCROLL_UPDATE, slot as u32, hwnd, 1],
                128,
            )
        }
        WM_MOUSEWHEEL => {
            let Some(slot) = browser_by_hwnd(cpu, hwnd) else {
                return Some(0);
            };
            let (_, vh) = client_size(cpu, hwnd);
            let delta = (wp >> 16) as i16 as i32;
            let Some(b) = browser(cpu, slot) else {
                return Some(0);
            };
            let max_y = b.layout.as_ref().map_or(0, |l| (l.height - vh).max(0));
            b.scroll_y = (b.scroll_y - delta / 120 * 48).clamp(0, max_y);
            task::start(
                cpu,
                task::SHDOCVW,
                vec![K_SCROLL_UPDATE, slot as u32, hwnd, 1],
                128,
            )
        }
        WM_KEYDOWN => {
            let Some(slot) = browser_by_hwnd(cpu, hwnd) else {
                return defwnd::def_window_proc(cpu, args);
            };
            let (vw, vh) = client_size(cpu, hwnd);
            if wp == VK_BACK {
                let target = {
                    let Some(b) = browser(cpu, slot) else {
                        return Some(0);
                    };
                    if b.history_pos > 0 {
                        b.history_pos -= 1;
                        b.history.get(b.history_pos).cloned()
                    } else {
                        None
                    }
                };
                if let Some(url) = target {
                    return navigate_to(cpu, slot, &url, false);
                }
                return Some(0);
            }
            let Some(b) = browser(cpu, slot) else {
                return Some(0);
            };
            let max_y = b.layout.as_ref().map_or(0, |l| (l.height - vh).max(0));
            let max_x = b.layout.as_ref().map_or(0, |l| (l.width - vw).max(0));
            match wp {
                VK_UP => b.scroll_y = (b.scroll_y - 24).clamp(0, max_y),
                VK_DOWN => b.scroll_y = (b.scroll_y + 24).clamp(0, max_y),
                VK_PRIOR => b.scroll_y = (b.scroll_y - vh.max(24)).clamp(0, max_y),
                VK_NEXT => b.scroll_y = (b.scroll_y + vh.max(24)).clamp(0, max_y),
                VK_HOME => b.scroll_y = 0,
                VK_END => b.scroll_y = max_y,
                VK_LEFT => b.scroll_x = (b.scroll_x - 24).clamp(0, max_x),
                VK_RIGHT => b.scroll_x = (b.scroll_x + 24).clamp(0, max_x),
                _ => return defwnd::def_window_proc(cpu, args),
            }
            task::start(
                cpu,
                task::SHDOCVW,
                vec![K_SCROLL_UPDATE, slot as u32, hwnd, 1],
                128,
            )
        }
        WM_SETCURSOR => {
            if lp & 0xFFFF == HTCLIENT
                && let Some(slot) = browser_by_hwnd(cpu, hwnd)
            {
                let at = user32::user(cpu).input.cursor;
                let origin = user32::user(cpu).screen_client(hwnd);
                let over_link = browser(cpu, slot).is_some_and(|b| {
                    b.layout.as_ref().is_some_and(|l| {
                        l.link_at(
                            at.0 - origin.left + b.scroll_x,
                            at.1 - origin.top + b.scroll_y,
                        )
                        .is_some()
                    })
                });
                if over_link {
                    let hand = user32::resource::system_cursor(cpu, IDC_HAND);
                    user32::input::set_cursor(cpu, &[hand]);
                    return Some(1);
                }
            }
            defwnd::def_window_proc(cpu, args)
        }
        WM_LBUTTONDOWN => {
            let Some(slot) = browser_by_hwnd(cpu, hwnd) else {
                return Some(0);
            };
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = (lp >> 16) as i16 as i32;
            let href = browser(cpu, slot).and_then(|b| {
                b.layout
                    .as_ref()?
                    .link_at(x + b.scroll_x, y + b.scroll_y)
                    .map(|l| l.href.clone())
            });
            if let Some(href) = href {
                return navigate_to(cpu, slot, &href, true);
            }
            // Focus the browser child window so arrow/PageUp/PageDown keys work.
            task::start(cpu, task::SHDOCVW, vec![K_MOVE, hwnd, SW_SHOW, 2], 0)
        }
        _ => defwnd::def_window_proc(cpu, args),
    }
}

// --- Task state machine (`task::SHDOCVW`) ---

pub(super) fn step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.var(0) {
        K_ACTIVATE => activate_step(cpu, t, value),
        K_MOVE => move_step(cpu, t),
        K_DEACTIVATE => deactivate_step(cpu, t),
        K_PAINT => paint_step(cpu, t, value),
        K_SCROLL_UPDATE => scroll_update_step(cpu, t),
        K_RELEASE_LIST => release_list_step(cpu, t),
        K_NAV_EVENTS => nav_events_step(cpu, t),
        K_ADVISE => advise_step(cpu, t, value),
        _ => Next::Done(S_OK),
    }
}

fn deactivate_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let hwnd = t.var(1);
    let ip = t.var(2);
    match t.step {
        0 if hwnd != 0 => Next::call(user32_fn(cpu, "DestroyWindow"), &[hwnd], 1),
        0 | 1 if ip != 0 => {
            if let Some(m) = ole32::method(cpu, ip, 11) {
                Next::call(m, &[ip], 2)
            } else if let Some(m) = ole32::method(cpu, ip, 2) {
                Next::call(m, &[ip], 3)
            } else {
                Next::Done(S_OK)
            }
        }
        2 if ip != 0 => {
            if let Some(m) = ole32::method(cpu, ip, 2) {
                Next::call(m, &[ip], 3)
            } else {
                Next::Done(S_OK)
            }
        }
        _ => Next::Done(S_OK),
    }
}

fn advise_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let slot = t.var(1) as usize;
    let kind = t.var(2);
    let sink = t.var(3);
    let out = t.var(4);
    let expected = match kind {
        CP_EVENTS2 => DIID_DWEBBROWSEREVENTS2,
        CP_EVENTS => DIID_DWEBBROWSEREVENTS,
        _ => IID_IPROPERTYNOTIFYSINK,
    };
    match t.step {
        0 => {
            expected.write(cpu, t.scratch + S_BUF);
            cpu.bus.guest_write_32(t.scratch + S_BUF + 16, 0);
            if let Some(qi) = ole32::method(cpu, sink, 0) {
                Next::call(qi, &[sink, t.scratch + S_BUF, t.scratch + S_BUF + 16], 1)
            } else {
                Next::Done(CONNECT_E_CANNOTCONNECT)
            }
        }
        1 => {
            let queried = if value == S_OK {
                cpu.bus.guest_read_32(t.scratch + S_BUF + 16)
            } else {
                0
            };
            if queried != 0 {
                return finish_advise(cpu, slot, kind, queried, out);
            }
            // Fallback to IDispatch for dispinterface event sinks.
            if kind == CP_EVENTS2 || kind == CP_EVENTS {
                IID_IDISPATCH.write(cpu, t.scratch + S_BUF);
                cpu.bus.guest_write_32(t.scratch + S_BUF + 16, 0);
                if let Some(qi) = ole32::method(cpu, sink, 0) {
                    return Next::call(qi, &[sink, t.scratch + S_BUF, t.scratch + S_BUF + 16], 2);
                }
            }
            Next::Done(CONNECT_E_CANNOTCONNECT)
        }
        2 => {
            let queried = if value == S_OK {
                cpu.bus.guest_read_32(t.scratch + S_BUF + 16)
            } else {
                0
            };
            if queried != 0 {
                finish_advise(cpu, slot, kind, queried, out)
            } else {
                Next::Done(CONNECT_E_CANNOTCONNECT)
            }
        }
        _ => Next::Done(CONNECT_E_CANNOTCONNECT),
    }
}

fn finish_advise(cpu: &mut Cpu, slot: usize, kind: u32, queried: u32, out: u32) -> Next {
    let Some(b) = browser(cpu, slot) else {
        if let Some(rel) = ole32::method(cpu, queried, 2) {
            return Next::call(rel, &[queried], 9);
        }
        return Next::Done(E_FAIL);
    };
    let list = match kind {
        CP_EVENTS2 => &mut b.sinks_events2,
        CP_EVENTS => &mut b.sinks_events,
        _ => &mut b.sinks_prop,
    };
    let idx = list.iter().position(|&s| s == 0).unwrap_or(list.len());
    if idx == list.len() {
        list.push(queried);
    } else {
        list[idx] = queried;
    }
    cpu.bus.guest_write_32(out, (idx + 1) as u32);
    Next::Done(S_OK)
}

fn activate_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let slot = t.var(1) as usize;
    let site = t.var(2);
    let fallback_parent = t.var(3);
    let ui_activate = t.var(4);
    let in_place = t.var(5);

    match t.step {
        // Step 0: If already active, show and optionally UI-activate; else
        // QueryInterface(client_site, IID_IOleInPlaceSite, &out).
        0 => {
            let existing = browser(cpu, slot).map(|b| {
                (
                    b.hwnd,
                    b.in_place_site,
                    b.rect_left,
                    b.rect_top,
                    (b.rect_right - b.rect_left).max(0),
                    (b.rect_bottom - b.rect_top).max(0),
                )
            });
            if let Some((hwnd, existing_ip, l, top, w, h)) = existing
                && hwnd != 0
            {
                t.set(5, existing_ip);
                if let Some(b) = browser(cpu, slot) {
                    b.visible = true;
                }
                return Next::call(
                    user32_fn(cpu, "MoveWindow"),
                    &[hwnd, l as u32, top as u32, w as u32, h as u32, 1],
                    11,
                );
            }
            if site == 0 {
                return create_or_show_window(cpu, t, slot, fallback_parent, 5);
            }
            IID_IOLEINPLACESITE.write(cpu, t.scratch + S_BUF);
            cpu.bus.guest_write_32(t.scratch + S_BUF + 16, 0);
            if let Some(qi) = ole32::method(cpu, site, 0) {
                Next::call(qi, &[site, t.scratch + S_BUF, t.scratch + S_BUF + 16], 1)
            } else {
                create_or_show_window(cpu, t, slot, fallback_parent, 5)
            }
        }
        // Step 1: Call IOleInPlaceSite::CanInPlaceActivate.
        1 => {
            let ip = if value == S_OK {
                cpu.bus.guest_read_32(t.scratch + S_BUF + 16)
            } else {
                0
            };
            t.set(5, ip);
            let old_ip =
                browser(cpu, slot).map_or(0, |b| std::mem::replace(&mut b.in_place_site, ip));
            if old_ip != 0
                && let Some(rel) = ole32::method(cpu, old_ip, 2)
            {
                return Next::call(rel, &[old_ip], 9);
            }
            if ip == 0 {
                return create_or_show_window(cpu, t, slot, fallback_parent, 5);
            }
            if let Some(m) = ole32::method(cpu, ip, 5) {
                Next::call(m, &[ip], 2)
            } else {
                create_or_show_window(cpu, t, slot, fallback_parent, 5)
            }
        }
        // Step 9: Old in_place_site released; proceed with CanInPlaceActivate.
        9 => {
            if in_place == 0 {
                return create_or_show_window(cpu, t, slot, fallback_parent, 5);
            }
            if let Some(m) = ole32::method(cpu, in_place, 5) {
                Next::call(m, &[in_place], 2)
            } else {
                create_or_show_window(cpu, t, slot, fallback_parent, 5)
            }
        }
        // Step 2: Check CanInPlaceActivate result, then call OnInPlaceActivate.
        2 => {
            if value != S_OK {
                if let Some(b) = browser(cpu, slot) {
                    b.in_place_site = 0;
                }
                if in_place != 0
                    && let Some(rel) = ole32::method(cpu, in_place, 2)
                {
                    return Next::call(rel, &[in_place], 10);
                }
                return Next::Done(E_FAIL);
            }
            if let Some(m) = ole32::method(cpu, in_place, 6) {
                Next::call(m, &[in_place], 3)
            } else {
                create_or_show_window(cpu, t, slot, fallback_parent, 5)
            }
        }
        10 => Next::Done(E_FAIL),
        // Step 3: Call IOleInPlaceSite::GetWindow(&parent_hwnd).
        3 => {
            cpu.bus.guest_write_32(t.scratch + S_BUF, 0);
            if let Some(m) = ole32::method(cpu, in_place, 3) {
                Next::call(m, &[in_place, t.scratch + S_BUF], 4)
            } else {
                create_or_show_window(cpu, t, slot, fallback_parent, 5)
            }
        }
        // Step 4: Register class if needed, then create/show window.
        4 => {
            let parent = if value == S_OK {
                let p = cpu.bus.guest_read_32(t.scratch + S_BUF);
                if p != 0 { p } else { fallback_parent }
            } else {
                fallback_parent
            };
            t.set(3, parent);
            create_or_show_window(cpu, t, slot, parent, 5)
        }
        // Step 5: RegisterClassA returned; create window if it succeeded.
        5 => {
            if value == 0 && !state(cpu).class_registered {
                return fail_activate(cpu, slot, in_place);
            }
            state(cpu).class_registered = true;
            let existing = browser(cpu, slot).map_or(0, |b| b.hwnd);
            if existing != 0 {
                return Next::call(user32_fn(cpu, "ShowWindow"), &[existing, SW_SHOW], 6);
            }
            let (parent, l, top, w, h) =
                browser(cpu, slot).map_or((fallback_parent, 0, 0, 300, 200), |b| {
                    let w = (b.rect_right - b.rect_left).max(0);
                    let h = (b.rect_bottom - b.rect_top).max(0);
                    (fallback_parent, b.rect_left, b.rect_top, w, h)
                });
            cpu.bus.guest_write_bytes(t.scratch + S_CLASS, CLASS_NAME);
            let style =
                WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | WS_VSCROLL | WS_HSCROLL;
            Next::call(
                user32_fn(cpu, "CreateWindowExA"),
                &[
                    WS_EX_CLIENTEDGE,
                    t.scratch + S_CLASS,
                    0,
                    style,
                    l as u32,
                    top as u32,
                    w as u32,
                    h as u32,
                    parent,
                    0,
                    DLL.base,
                    0,
                ],
                6,
            )
        }
        // Step 6: Record HWND (if created) and call OnUIActivate if asked.
        6 => {
            let hwnd = {
                let existing = browser(cpu, slot).map_or(0, |b| b.hwnd);
                if existing != 0 {
                    existing
                } else {
                    if let Some(b) = browser(cpu, slot) {
                        b.hwnd = value;
                        b.parent_hwnd = fallback_parent;
                        b.visible = value != 0;
                    }
                    value
                }
            };
            if hwnd == 0 {
                return fail_activate(cpu, slot, in_place);
            }
            if ui_activate != 0
                && in_place != 0
                && let Some(m) = ole32::method(cpu, in_place, 7)
            {
                return Next::call(m, &[in_place], 7);
            }
            Next::call(user32_fn(cpu, "InvalidateRect"), &[hwnd, 0, 1], 8)
        }
        11 => {
            let hwnd = browser(cpu, slot).map_or(0, |b| b.hwnd);
            if hwnd != 0 {
                Next::call(user32_fn(cpu, "ShowWindow"), &[hwnd, SW_SHOW], 6)
            } else {
                Next::Done(S_OK)
            }
        }
        12 => {
            if in_place != 0
                && let Some(rel) = ole32::method(cpu, in_place, 2)
            {
                return Next::call(rel, &[in_place], 10);
            }
            Next::Done(E_FAIL)
        }
        7 => {
            let hwnd = browser(cpu, slot).map_or(0, |b| b.hwnd);
            if hwnd != 0 {
                Next::call(user32_fn(cpu, "InvalidateRect"), &[hwnd, 0, 1], 8)
            } else {
                Next::Done(S_OK)
            }
        }
        _ => Next::Done(S_OK),
    }
}

fn create_or_show_window(
    cpu: &mut Cpu,
    t: &mut Task,
    slot: usize,
    parent: u32,
    next_step: u16,
) -> Next {
    let existing = browser(cpu, slot).map_or(0, |b| b.hwnd);
    if existing != 0 {
        if let Some(b) = browser(cpu, slot) {
            b.visible = true;
        }
        return Next::call(user32_fn(cpu, "ShowWindow"), &[existing, SW_SHOW], 6);
    }
    if !state(cpu).class_registered {
        cpu.bus.guest_write_bytes(t.scratch + S_CLASS, CLASS_NAME);
        let wc = t.scratch + S_BUF;
        cpu.bus.guest_fill(wc, 40, 0);
        cpu.bus.guest_write_32(wc, 0x0003); // CS_HREDRAW | CS_VREDRAW
        cpu.bus
            .guest_write_32(wc + 4, shdocvw_fn("WebBrowserWndProc"));
        cpu.bus.guest_write_32(wc + 16, DLL.base);
        let arrow = user32::resource::system_cursor(cpu, 32512);
        cpu.bus.guest_write_32(wc + 24, arrow);
        cpu.bus.guest_write_32(wc + 36, t.scratch + S_CLASS);
        return Next::call(user32_fn(cpu, "RegisterClassA"), &[wc], next_step);
    }
    let (l, top, w, h) = browser(cpu, slot).map_or((0, 0, 300, 200), |b| {
        (
            b.rect_left,
            b.rect_top,
            (b.rect_right - b.rect_left).max(0),
            (b.rect_bottom - b.rect_top).max(0),
        )
    });
    cpu.bus.guest_write_bytes(t.scratch + S_CLASS, CLASS_NAME);
    let style = WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | WS_VSCROLL | WS_HSCROLL;
    Next::call(
        user32_fn(cpu, "CreateWindowExA"),
        &[
            WS_EX_CLIENTEDGE,
            t.scratch + S_CLASS,
            0,
            style,
            l as u32,
            top as u32,
            w as u32,
            h as u32,
            parent,
            0,
            DLL.base,
            0,
        ],
        6,
    )
}

fn move_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let hwnd = t.var(1);
    let show = t.var(2);
    let mode = t.var(3);
    match t.step {
        0 if mode == 2 => Next::call(user32_fn(cpu, "SetFocus"), &[hwnd], 2),
        0 if mode != 0 => Next::call(
            user32_fn(cpu, "MoveWindow"),
            &[hwnd, t.var(4), t.var(5), t.var(6), t.var(7), 1],
            1,
        ),
        0 | 1 => Next::call(user32_fn(cpu, "ShowWindow"), &[hwnd, show], 2),
        _ => Next::Done(S_OK),
    }
}

fn fail_activate(cpu: &mut Cpu, slot: usize, in_place: u32) -> Next {
    if let Some(b) = browser(cpu, slot) {
        b.in_place_site = 0;
    }
    if in_place != 0 {
        if let Some(m) = ole32::method(cpu, in_place, 11) {
            return Next::call(m, &[in_place], 12);
        }
        if let Some(rel) = ole32::method(cpu, in_place, 2) {
            return Next::call(rel, &[in_place], 10);
        }
    }
    Next::Done(E_FAIL)
}

fn paint_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let slot = t.var(1) as usize;
    let hwnd = t.var(2);
    let ps = t.scratch + S_PAINT;
    match t.step {
        0 => Next::call(user32_fn(cpu, "BeginPaint"), &[hwnd, ps], 1),
        1 => {
            let hdc = value;
            if hdc != 0 {
                // After loading a save state, rebuild skipped doc/image caches
                // lazily from the persisted URL while keeping scroll position.
                let reload_url = browser(cpu, slot)
                    .filter(|b| b.doc.is_none() && !b.url.is_empty())
                    .map(|b| b.url.clone());
                if let Some(url) = reload_url {
                    load_document(cpu, slot, &url);
                }
                let (vw, vh) = client_size(cpu, hwnd);
                // Temporarily take caches so we can pass `&mut Cpu` cleanly.
                let taken = browser(cpu, slot).map(|b| {
                    let needs_layout = b.layout.is_none() || b.layout_width != vw;
                    (
                        std::mem::take(&mut b.doc),
                        std::mem::take(&mut b.images),
                        std::mem::take(&mut b.fonts),
                        std::mem::take(&mut b.layout),
                        needs_layout,
                        b.scroll_x,
                        b.scroll_y,
                    )
                });
                if let Some((
                    Some(doc),
                    images,
                    mut fonts,
                    mut layout,
                    needs_layout,
                    mut sx,
                    mut sy,
                )) = taken
                {
                    if needs_layout {
                        layout = Some(render::layout_document(
                            cpu, hdc, &doc, &images, &mut fonts, vw,
                        ));
                    }
                    if let Some(ref l) = layout {
                        let max_x = (l.width - vw).max(0);
                        let max_y = (l.height - vh).max(0);
                        sx = sx.clamp(0, max_x);
                        sy = sy.clamp(0, max_y);
                        render::paint_layout(
                            cpu,
                            hdc,
                            &doc,
                            l,
                            &images,
                            &mut fonts,
                            render::Viewport {
                                width: vw,
                                height: vh,
                                scroll_x: sx,
                                scroll_y: sy,
                            },
                        );
                    }
                    let mut owned: Vec<u32> = fonts.values().copied().collect();
                    owned.sort_unstable();
                    if let Some(b) = browser(cpu, slot) {
                        b.doc = Some(doc);
                        b.images = images;
                        b.fonts = fonts;
                        b.owned_fonts = owned;
                        b.layout = layout;
                        b.layout_width = vw;
                        b.scroll_x = sx;
                        b.scroll_y = sy;
                    }
                } else if let Some((_, images, fonts, layout, _, _, _)) = taken {
                    // Empty browser: fill white.
                    if let Some(brush) = gdi32::create_solid_brush(cpu, &[html::rgb(255, 255, 255)])
                    {
                        user32::paint::fill(cpu, hdc, Rect::sized(0, 0, vw, vh), brush);
                        gdi32::delete_object(cpu, &[brush]);
                    }
                    if let Some(b) = browser(cpu, slot) {
                        b.images = images;
                        b.fonts = fonts;
                        b.layout = layout;
                    }
                }
            }
            Next::call(user32_fn(cpu, "EndPaint"), &[hwnd, ps], 2)
        }
        2 => {
            // Update vertical scrollbar only when its parameters changed so
            // SetScrollInfo cannot oscillate with WM_SIZE / WM_PAINT.
            let params = scroll_params(cpu, slot, hwnd, SB_VERT);
            let changed = browser(cpu, slot).is_some_and(|b| {
                let c = b.last_vscroll != Some(params);
                b.last_vscroll = Some(params);
                c
            });
            if changed {
                write_scroll_struct(cpu, params, t.scratch + S_BUF);
                Next::call(
                    user32_fn(cpu, "SetScrollInfo"),
                    &[hwnd, SB_VERT, t.scratch + S_BUF, 1],
                    3,
                )
            } else {
                paint_hscroll(cpu, slot, hwnd, t)
            }
        }
        3 => paint_hscroll(cpu, slot, hwnd, t),
        _ => Next::Done(0),
    }
}

fn paint_hscroll(cpu: &mut Cpu, slot: usize, hwnd: u32, t: &Task) -> Next {
    let params = scroll_params(cpu, slot, hwnd, SB_HORZ);
    let changed = browser(cpu, slot).is_some_and(|b| {
        let c = b.last_hscroll != Some(params);
        b.last_hscroll = Some(params);
        c
    });
    if changed {
        write_scroll_struct(cpu, params, t.scratch + S_BUF);
        Next::call(
            user32_fn(cpu, "SetScrollInfo"),
            &[hwnd, SB_HORZ, t.scratch + S_BUF, 1],
            4,
        )
    } else {
        Next::Done(0)
    }
}

fn scroll_params(cpu: &mut Cpu, slot: usize, hwnd: u32, bar: u32) -> (i32, i32, i32) {
    let (vw, vh) = client_size(cpu, hwnd);
    browser(cpu, slot).map_or((0, 0, 0), |b| {
        let (lw, lh) = b.layout.as_ref().map_or((vw, vh), |l| (l.width, l.height));
        if bar == SB_VERT {
            (lh.max(1) - 1, vh.max(1), b.scroll_y)
        } else {
            (lw.max(1) - 1, vw.max(1), b.scroll_x)
        }
    })
}

fn write_scroll_struct(cpu: &mut Cpu, (max, page, pos): (i32, i32, i32), at: u32) {
    cpu.bus.guest_write_32(at, 28); // cbSize
    cpu.bus.guest_write_32(at + 4, SIF_ALL);
    cpu.bus.guest_write_32(at + 8, 0); // nMin
    cpu.bus.guest_write_32(at + 12, max as u32);
    cpu.bus.guest_write_32(at + 16, page as u32);
    cpu.bus.guest_write_32(at + 20, pos as u32);
    cpu.bus.guest_write_32(at + 24, 0);
}

fn scroll_update_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let slot = t.var(1) as usize;
    let hwnd = t.var(2);
    let repaint = t.var(3);
    match t.step {
        0 => {
            let params = scroll_params(cpu, slot, hwnd, SB_VERT);
            if let Some(b) = browser(cpu, slot) {
                b.last_vscroll = Some(params);
            }
            write_scroll_struct(cpu, params, t.scratch + S_BUF);
            Next::call(
                user32_fn(cpu, "SetScrollInfo"),
                &[hwnd, SB_VERT, t.scratch + S_BUF, 1],
                1,
            )
        }
        1 => {
            let params = scroll_params(cpu, slot, hwnd, SB_HORZ);
            if let Some(b) = browser(cpu, slot) {
                b.last_hscroll = Some(params);
            }
            write_scroll_struct(cpu, params, t.scratch + S_BUF);
            Next::call(
                user32_fn(cpu, "SetScrollInfo"),
                &[hwnd, SB_HORZ, t.scratch + S_BUF, 1],
                2,
            )
        }
        2 if repaint != 0 => Next::call(user32_fn(cpu, "InvalidateRect"), &[hwnd, 0, 1], 3),
        _ => Next::Done(0),
    }
}

fn release_list_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    if t.step == 0 {
        let hwnd = t.var(1);
        if hwnd != 0 {
            return Next::call(user32_fn(cpu, "DestroyWindow"), &[hwnd], 1);
        }
    }
    let idx = t.var(2) as usize;
    let pos = 3 + idx;
    if pos >= t.vars.len() {
        return Next::Done(0);
    }
    t.set(2, (idx + 1) as u32);
    let obj = t.var(pos);
    if let Some(m) = ole32::method(cpu, obj, 2) {
        return Next::call(m, &[obj], 1);
    }
    release_list_step(cpu, t)
}

fn nav_events_step(cpu: &mut Cpu, t: &mut Task) -> Next {
    let slot = t.var(1) as usize;
    let hwnd = t.var(2);
    // Free the BSTR allocated for the previous Invoke call.
    let prev_bstr = t.var(4);
    if prev_bstr != 0 {
        oleaut32::free_bstr(cpu, prev_bstr);
        t.set(4, 0);
    }
    // Step 0: invalidate window first so it repaints the new page.
    if t.step == 0 && hwnd != 0 {
        return Next::call(user32_fn(cpu, "InvalidateRect"), &[hwnd, 0, 1], 1);
    }
    // Fire NavigateComplete2 (252) and DocumentComplete (259) to live sinks.
    let sink_count = t.vars.len().saturating_sub(5);
    loop {
        let phase = t.var(3) as usize;
        if sink_count == 0 || phase >= sink_count * 2 {
            return Next::Done(S_OK);
        }
        t.set(3, (phase + 1) as u32);
        let sink = t.var(5 + phase / 2);
        let still_advised = browser(cpu, slot).is_some_and(|b| b.sinks_events2.contains(&sink));
        if !still_advised {
            continue;
        }
        let dispid = if phase.is_multiple_of(2) { 252 } else { 259 };
        let Some(invoke) = ole32::method(cpu, sink, 6) else {
            continue;
        };
        let Some(wb_disp) = iface_for(cpu, slot, V_WEBBROWSER2) else {
            return Next::Done(S_OK);
        };
        let url = browser(cpu, slot)
            .map(|b| b.url.clone())
            .unwrap_or_default();
        let bstr = alloc_bstr(cpu, &url);
        t.set(4, bstr);
        // DISPPARAMS: 2 args in reverse order: [0] = VT_VARIANT|VT_BYREF
        // -> URL, [1] = VT_DISPATCH (pDisp).
        let args_at = t.scratch + S_BUF;
        let url_var = args_at + 32;
        let dp_at = args_at + 48;
        let iid_null = args_at + 64;
        cpu.bus.guest_fill(args_at, 80, 0);
        // url_var: VT_BSTR
        cpu.bus.guest_write_16(url_var, VT_BSTR);
        cpu.bus.guest_write_32(url_var + 8, bstr);
        // rgvarg[0]: VT_BYREF | VT_VARIANT -> url_var
        cpu.bus.guest_write_16(args_at, VT_BYREF | VT_VARIANT);
        cpu.bus.guest_write_32(args_at + 8, url_var);
        // rgvarg[1]: VT_DISPATCH -> wb_disp
        cpu.bus.guest_write_16(args_at + 16, VT_DISPATCH);
        cpu.bus.guest_write_32(args_at + 24, wb_disp);
        // DISPPARAMS
        cpu.bus.guest_write_32(dp_at, args_at);
        cpu.bus.guest_write_32(dp_at + 8, 2); // cArgs
        return Next::call(
            invoke,
            &[
                sink, dispid, iid_null, 0, 1, /* DISPATCH_METHOD */
                dp_at, 0, 0, 0,
            ],
            1,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_executes_arrays_and_document_write() {
        let mut engine = script::Engine::new();
        let js = r#"
            var Titel = new Array(5);
            var Besonders = new Array(5);
            for (i = 0; i < Besonders.length; ++i) Besonders[i] = new Array(4);
            Titel[1] = "Aragorn";
            Besonders[1][2] = 1;
            function Show(n) {
                window.document.write("<b>" + Titel[n] + "</b>");
                if (Besonders[n][2] == 1) window.document.write("<i>*</i>");
            }
            Show(1);
        "#;
        let out = engine.eval(js);
        assert_eq!(out, "<b>Aragorn</b><i>*</i>");
    }

    #[test]
    fn html_parses_entities_styles_and_scripts() {
        let src = r##"
            <html>
            <head>
                <title>Test &auml;&ouml;&uuml;&szlig;</title>
                <style>a:link { text-decoration: none }</style>
                <script src="data.js"></script>
            </head>
            <body bgcolor="#eee9dd" topmargin="0" leftmargin="0">
                <script>Emit();</script>
            </body>
            </html>
        "##;
        let doc = html::parse(src, |path| {
            assert_eq!(path, "data.js");
            Some("function Emit() { document.write('<a href=\"p2.htm\">Next</a>'); }".to_string())
        });
        assert_eq!(doc.title, "Test äöüß");
        assert_eq!(doc.body_bgcolor, html::rgb(0xEE, 0xE9, 0xDD));
        assert!(!doc.link_underline);
        assert_eq!(doc.top_margin, 0);
        assert_eq!(doc.left_margin, 0);
        assert!(
            doc.nodes
                .iter()
                .any(|n| matches!(n, html::Node::Element(e) if e.tag == "a"))
        );
    }

    #[test]
    fn resolves_relative_and_parent_paths() {
        assert_eq!(
            resolve_url("C:\\Games\\Links\\links1.html", "links2.html"),
            "C:\\Games\\Links\\links2.html"
        );
        assert_eq!(
            resolve_local_path("C:\\Games\\Links", "../Grusskarten/online/pfeil1.gif"),
            "C:\\Games\\Grusskarten\\online\\pfeil1.gif"
        );
        assert_eq!(
            resolve_url("file:///C:/Games/Lexikon/start.htm", "aragorn.htm#top"),
            "C:\\Games\\Lexikon\\aragorn.htm"
        );
        assert_eq!(
            url_to_win_path("file://localhost/C:/Games/Lexikon/start.htm?v=1#top"),
            "C:\\Games\\Lexikon\\start.htm"
        );
        assert_eq!(
            resolve_local_path("C:\\Games\\Links", "/img/a.gif?cache=1"),
            "C:\\img\\a.gif"
        );
        // Non-ASCII UTF-8 bytes at byte index 10 must not panic.
        assert_eq!(
            url_to_win_path("file:///C:/Grußkarten/index.htm"),
            "C:\\Grußkarten\\index.htm"
        );
    }

    #[test]
    fn script_handles_utf8_escapes_compound_assign_and_bounds() {
        let mut engine = script::Engine::new();
        let js = r#"
            <!-- comment
            var s = "Gr\üße";
            var s;
            s += "!";
            var n = 2;
            while (n-->0) { s += "."; }
            if (n === -1) document.write(s);
            -->
        "#;
        assert_eq!(engine.eval(js), "Grüße!..");

        // String doubling loop stays bounded and cannot OOM.
        let mut bounded = script::Engine::new();
        let boom = r#"
            var x = "aaaaaaaaaa";
            for (var i = 0; i < 30; ++i) { x = x + x; }
            document.write("ok");
        "#;
        assert_eq!(bounded.eval(boom), "ok");
    }

    #[test]
    fn html_handles_non_ascii_colors_comments_and_missing_head_close() {
        assert_eq!(html::parse_color("#aäöb"), None);
        assert_eq!(
            html::parse_color("#eee9dd"),
            Some(html::rgb(0xEE, 0xE9, 0xDD))
        );

        // `<script src>` ignores fallback body; commented `<script>` is
        // skipped; missing `</head>` still emits body elements.
        let src = r#"
            <html>
            <head>
                <title>Edge</title>
                <!-- <script>document.write("BAD1");</script> -->
                <script src="ext.js">document.write("BAD2");</script>
            <p>Hello</p>
            </html>
        "#;
        let doc = html::parse(src, |_| Some("document.write('<b>OK</b>');".to_string()));
        assert_eq!(doc.title, "Edge");
        assert!(
            doc.nodes
                .iter()
                .any(|n| matches!(n, html::Node::Element(e) if e.tag == "p"))
        );
        let rendered = format!("{:?}", doc.nodes);
        assert!(rendered.contains("OK"));
        assert!(!rendered.contains("BAD1"));
        assert!(!rendered.contains("BAD2"));
        // `<style><!-- ... --></style>` preserves CSS rules.
        let css_html = r#"
            <html><head>
            <style type="text/css"><!--
                a:link { text-decoration: none }
            --></style>
            </head><body><a href="x.htm">X</a></body></html>
        "#;
        let css_doc = html::parse(css_html, |_| None);
        assert!(!css_doc.link_underline);
    }
}
