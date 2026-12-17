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
use super::oleaut32::{self, variant};
use super::stubs::{self, Dll};
use super::task::{self, Next, Task};
use super::user32::{self, defwnd};
use crate::cpu::Cpu;
use std::collections::{HashMap, HashSet, VecDeque};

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
const DISP_E_BADPARAMCOUNT: u32 = 0x8002_000E;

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
const VT_EMPTY: u16 = 0;
const VT_I4: u16 = 3;
const VT_BSTR: u16 = 8;
const VT_DISPATCH: u16 = 9;
const VT_BOOL: u16 = 11;
const VT_VARIANT: u16 = 12;
const VT_BYREF: u16 = 0x4000;

const DISPATCH_METHOD: u32 = 1;
const DISPATCH_PROPERTYGET: u32 = 2;
const DISPATCH_PROPERTYPUT: u32 = 4;
const DISPID_UNKNOWN: u32 = 0xFFFF_FFFF;
const DISPID_REFRESH: i32 = -550;

const REFRESH_TIMER_ID: u32 = 0x5742_0001;
const WM_TIMER: u32 = 0x0113;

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
/// The most frames whose pages are read.
const MAX_FRAMES: usize = 256;
/// How deep frameset pages can show in the frames of others.
const MAX_FRAME_PAGES: usize = 4;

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
    /// Persisted raw HTML bytes and fetched resource bytes (scripts, images,
    /// frames) so loading a save state reproduces the exact page without disk
    /// I/O or drive timing drift.
    saved_html: Option<Vec<u8>>,
    saved_base_dir: String,
    saved_code_page: u32,
    saved_clock_ms: i64,
    saved_resources: Vec<(String, Vec<u8>)>,
    frame_urls: Vec<(String, String)>,
    pending_anchor: Option<String>,
    pending_nav_url: String,
    pending_nav_push_history: bool,
    pending_nav_history_pos: Option<usize>,
    refresh_url: Option<String>,
    refresh_delay_ms: u32,
    // Non-saved caches rebuilt lazily from saved_html/saved_resources.
    doc: Option<html::Document>,
    frame_docs: HashMap<String, html::Document>,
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
    owned_fonts,
    saved_html,
    saved_base_dir,
    saved_code_page,
    saved_clock_ms,
    saved_resources,
    frame_urls,
    pending_anchor,
    pending_nav_url,
    pending_nav_push_history,
    pending_nav_history_pos,
    refresh_url,
    refresh_delay_ms
} skip {
    doc,
    frame_docs,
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
    variant::bstr_text(cpu, ptr)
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

// --- Additional DLL registration exports ---

fn dll_register_server(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}

fn dll_unregister_server(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}

fn dll_install(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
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

fn read_wide_z(cpu: &mut Cpu, ptr: u32) -> String {
    if ptr == 0 {
        return String::new();
    }
    let mut units = Vec::new();
    for i in 0..256u32 {
        let addr = ptr.wrapping_add(i * 2);
        if !cpu.bus.guest_probe(addr, 2, false) {
            break;
        }
        let ch = cpu.bus.guest_read_16(addr);
        if ch == 0 {
            break;
        }
        units.push(ch);
    }
    String::from_utf16_lossy(&units)
}

/// The dispid of an IWebBrowser2 member, as exdisp.idl numbers them.
fn wb_dispid_by_name(name: &str) -> Option<i32> {
    Some(match name.to_ascii_lowercase().as_str() {
        "name" => 0,
        "goback" => 100,
        "goforward" => 101,
        "gohome" => 102,
        "gosearch" => 103,
        "navigate" => 104,
        "refresh" => DISPID_REFRESH,
        "refresh2" => 105,
        "stop" => 106,
        "application" => 200,
        "parent" => 201,
        "container" => 202,
        "document" => 203,
        "toplevelcontainer" => 204,
        "type" => 205,
        "left" => 206,
        "top" => 207,
        "width" => 208,
        "height" => 209,
        "locationname" => 210,
        "locationurl" => 211,
        "busy" => 212,
        "quit" => 300,
        "clienttowindow" => 301,
        "putproperty" => 302,
        "getproperty" => 303,
        "fullname" => 400,
        "path" => 401,
        "visible" => 402,
        "statusbar" => 403,
        "statustext" => 404,
        "toolbar" => 405,
        "menubar" => 406,
        "fullscreen" => 407,
        "navigate2" => 500,
        "querystatuswb" => 501,
        "execwb" => 502,
        "showbrowserbar" => 503,
        "offline" => 550,
        "silent" => 551,
        "registerasbrowser" => 552,
        "registerasdroptarget" => 553,
        "theatermode" => 554,
        "addressbar" => 555,
        "resizable" => 556,
        "hwnd" => -515,
        "readystate" => -525,
        _ => return None,
    })
}

fn dispatch_get_ids_of_names(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let rgsz_names = args[2];
    let c_names = args[3];
    let rg_dispid = args[5];
    if c_names == 0 {
        return Some(S_OK);
    }
    if !writable(cpu, rg_dispid, c_names.saturating_mul(4) as usize) {
        return Some(E_POINTER);
    }
    let mut all_known = true;
    for i in 0..c_names {
        let name_ptr = if cpu
            .bus
            .guest_probe(rgsz_names.wrapping_add(i * 4), 4, false)
        {
            cpu.bus.guest_read_32(rgsz_names.wrapping_add(i * 4))
        } else {
            0
        };
        let dispid = if i == 0 {
            let name = read_wide_z(cpu, name_ptr);
            wb_dispid_by_name(&name).map_or(DISPID_UNKNOWN, |id| id as u32)
        } else {
            DISPID_UNKNOWN
        };
        if dispid == DISPID_UNKNOWN {
            all_known = false;
        }
        cpu.bus
            .guest_write_32(rg_dispid.wrapping_add(i * 4), dispid);
    }
    Some(if all_known { S_OK } else { DISP_E_UNKNOWNNAME })
}

fn disp_arg_addr(cpu: &mut Cpu, p_disp_params: u32, index_from_left: u32) -> Option<u32> {
    if p_disp_params == 0 || !cpu.bus.guest_probe(p_disp_params, 16, false) {
        return None;
    }
    let rgvarg = cpu.bus.guest_read_32(p_disp_params);
    let c_args = cpu.bus.guest_read_32(p_disp_params + 8);
    if rgvarg == 0 || index_from_left >= c_args {
        return None;
    }
    // DISPPARAMS::rgvarg stores arguments in reverse order.
    let rev = c_args - 1 - index_from_left;
    let addr = rgvarg.wrapping_add(rev * 16);
    if cpu.bus.guest_probe(addr, 16, false) {
        Some(addr)
    } else {
        None
    }
}

/// The value that Invoke sets a property to, changed to the property's type
/// `vt` (VT_I4 or VT_BOOL) as VariantChangeType changes it: Err with the
/// HRESULT without a value, or for one that can't be changed.
fn put_value(cpu: &mut Cpu, p_disp_params: u32, vt: u16) -> Result<u32, u32> {
    let at = disp_arg_addr(cpu, p_disp_params, 0).ok_or(DISP_E_BADPARAMCOUNT)?;
    let value = variant::value(cpu, at)?;
    match variant::change(&value, vt, 0)? {
        variant::Out::Bits(_, bits) => Ok(bits as u32),
        _ => Err(variant::DISP_E_TYPEMISMATCH),
    }
}

/// Invoke's property put: the value goes to `put`, the vtable's method.
fn dispatch_put(
    cpu: &mut Cpu,
    this: u32,
    p_disp_params: u32,
    vt: u16,
    put: fn(&mut Cpu, &[u32]) -> Option<u32>,
) -> Option<u32> {
    match put_value(cpu, p_disp_params, vt) {
        Ok(v) => put(cpu, &[this, v]),
        Err(hr) => Some(hr),
    }
}

fn write_var_result_bstr(cpu: &mut Cpu, p_var_result: u32, s: &str) -> u32 {
    if p_var_result == 0 {
        return S_OK;
    }
    if !writable(cpu, p_var_result, 16) {
        return E_POINTER;
    }
    let bstr = alloc_bstr(cpu, s);
    if bstr == 0 {
        return E_OUTOFMEMORY;
    }
    cpu.bus.guest_fill(p_var_result, 16, 0);
    cpu.bus.guest_write_16(p_var_result, VT_BSTR);
    cpu.bus.guest_write_32(p_var_result + 8, bstr);
    S_OK
}

fn write_var_result_i4(cpu: &mut Cpu, p_var_result: u32, v: i32) -> u32 {
    if p_var_result == 0 {
        return S_OK;
    }
    if !writable(cpu, p_var_result, 16) {
        return E_POINTER;
    }
    cpu.bus.guest_fill(p_var_result, 16, 0);
    cpu.bus.guest_write_16(p_var_result, VT_I4);
    cpu.bus.guest_write_32(p_var_result + 8, v as u32);
    S_OK
}

fn write_var_result_bool(cpu: &mut Cpu, p_var_result: u32, v: bool) -> u32 {
    if p_var_result == 0 {
        return S_OK;
    }
    if !writable(cpu, p_var_result, 16) {
        return E_POINTER;
    }
    cpu.bus.guest_fill(p_var_result, 16, 0);
    cpu.bus.guest_write_16(p_var_result, VT_BOOL);
    cpu.bus.guest_write_16(
        p_var_result + 8,
        if v { VARIANT_TRUE } else { VARIANT_FALSE },
    );
    S_OK
}

fn dispatch_invoke(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    let dispid = args[1] as i32;
    let flags = args[4];
    let p_disp_params = args[5];
    let p_var_result = args[6];
    let Some(slot) = lookup(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let is_put = (flags & DISPATCH_PROPERTYPUT) != 0 && (flags & DISPATCH_PROPERTYGET) == 0;
    match dispid {
        0 => Some(write_var_result_bstr(
            cpu,
            p_var_result,
            "Microsoft Web Browser Control",
        )),
        100 => wb_go_back(cpu, &[this]),
        101 => wb_go_forward(cpu, &[this]),
        102 => wb_go_home(cpu, &[this]),
        103 => wb_go_search(cpu, &[this]),
        104 | 500 => {
            let url = disp_arg_addr(cpu, p_disp_params, 0)
                .and_then(|v| read_variant_string(cpu, v))
                .unwrap_or_default();
            navigate_to(cpu, slot, &url, true)
        }
        DISPID_REFRESH | 105 => wb_refresh(cpu, &[this]),
        106 => wb_stop(cpu, &[this]),
        200 | 201 => {
            if p_var_result != 0 {
                if !writable(cpu, p_var_result, 16) {
                    return Some(E_POINTER);
                }
                let Some(ptr) = iface_for(cpu, slot, V_WEBBROWSER2) else {
                    return Some(E_OUTOFMEMORY);
                };
                if let Some(b) = browser(cpu, slot) {
                    b.refs += 1;
                }
                cpu.bus.guest_fill(p_var_result, 16, 0);
                cpu.bus.guest_write_16(p_var_result, VT_DISPATCH);
                cpu.bus.guest_write_32(p_var_result + 8, ptr);
            }
            Some(S_OK)
        }
        202 => {
            if p_var_result != 0 && writable(cpu, p_var_result, 16) {
                cpu.bus.guest_fill(p_var_result, 16, 0);
                cpu.bus.guest_write_16(p_var_result, VT_DISPATCH);
            }
            Some(S_OK)
        }
        203 => {
            if browser(cpu, slot).is_some_and(|b| b.ready_state == 0) {
                if p_var_result != 0 && writable(cpu, p_var_result, 16) {
                    cpu.bus.guest_fill(p_var_result, 16, 0);
                    cpu.bus.guest_write_16(p_var_result, VT_DISPATCH);
                }
                Some(S_OK)
            } else {
                cpu.bus
                    .log_string("shdocvw: IDispatch::Invoke(Document) not implemented");
                Some(E_NOTIMPL)
            }
        }
        204 => Some(write_var_result_bool(cpu, p_var_result, false)),
        205 => {
            if browser(cpu, slot).is_none_or(|b| b.ready_state == 0) {
                return Some(E_FAIL);
            }
            Some(write_var_result_bstr(cpu, p_var_result, "HTML Document"))
        }
        206 => {
            if is_put {
                dispatch_put(cpu, this, p_disp_params, VT_I4, wb_put_left)
            } else {
                let v = browser(cpu, slot).map_or(0, |b| b.rect_left);
                Some(write_var_result_i4(cpu, p_var_result, v))
            }
        }
        207 => {
            if is_put {
                dispatch_put(cpu, this, p_disp_params, VT_I4, wb_put_top)
            } else {
                let v = browser(cpu, slot).map_or(0, |b| b.rect_top);
                Some(write_var_result_i4(cpu, p_var_result, v))
            }
        }
        208 => {
            if is_put {
                dispatch_put(cpu, this, p_disp_params, VT_I4, wb_put_width)
            } else {
                let v = browser(cpu, slot).map_or(0, |b| b.rect_right - b.rect_left);
                Some(write_var_result_i4(cpu, p_var_result, v))
            }
        }
        209 => {
            if is_put {
                dispatch_put(cpu, this, p_disp_params, VT_I4, wb_put_height)
            } else {
                let v = browser(cpu, slot).map_or(0, |b| b.rect_bottom - b.rect_top);
                Some(write_var_result_i4(cpu, p_var_result, v))
            }
        }
        210 => {
            let name = location_name(cpu, slot);
            Some(write_var_result_bstr(cpu, p_var_result, &name))
        }
        211 => {
            let cp = super::nls::ansi(cpu);
            let url = browser(cpu, slot)
                .map(|b| format_location_url(&b.url, cp))
                .unwrap_or_default();
            Some(write_var_result_bstr(cpu, p_var_result, &url))
        }
        212 => {
            if browser(cpu, slot).is_none_or(|b| b.ready_state == 0) {
                return Some(E_FAIL);
            }
            Some(write_var_result_bool(cpu, p_var_result, false))
        }
        300 => Some(E_FAIL),
        301 | 302 | 502 => wb_notimpl_logged(cpu, &[this]),
        303 => {
            if p_var_result != 0 && writable(cpu, p_var_result, 16) {
                cpu.bus.guest_fill(p_var_result, 16, 0);
            }
            Some(S_OK)
        }
        400 | 401 => Some(write_var_result_bstr(cpu, p_var_result, "")),
        402 => {
            if is_put {
                dispatch_put(cpu, this, p_disp_params, VT_BOOL, wb_put_visible)
            } else {
                let v = browser(cpu, slot).is_some_and(|b| b.visible);
                Some(write_var_result_bool(cpu, p_var_result, v))
            }
        }
        403 => dispatch_bool_prop(cpu, slot, is_put, p_disp_params, p_var_result, |b| {
            &mut b.status_bar
        }),
        404 => {
            if is_put {
                Some(S_OK)
            } else {
                Some(write_var_result_bstr(cpu, p_var_result, ""))
            }
        }
        501 => Some(write_var_result_i4(cpu, p_var_result, 0)),
        503 => Some(S_OK),
        // As `wb_get_hwnd`.
        -515 => Some(E_FAIL),
        -525 => {
            let rs = browser(cpu, slot).map_or(0, |b| b.ready_state as i32);
            Some(write_var_result_i4(cpu, p_var_result, rs))
        }
        405 => {
            if is_put {
                dispatch_put(cpu, this, p_disp_params, VT_I4, wb_put_tool_bar)
            } else {
                let v = browser(cpu, slot).map_or(-1, |b| b.tool_bar);
                Some(write_var_result_i4(cpu, p_var_result, v))
            }
        }
        406 => dispatch_bool_prop(cpu, slot, is_put, p_disp_params, p_var_result, |b| {
            &mut b.menu_bar
        }),
        407 => dispatch_bool_prop(cpu, slot, is_put, p_disp_params, p_var_result, |b| {
            &mut b.full_screen
        }),
        550 => dispatch_bool_prop(cpu, slot, is_put, p_disp_params, p_var_result, |b| {
            &mut b.offline
        }),
        551 => dispatch_bool_prop(cpu, slot, is_put, p_disp_params, p_var_result, |b| {
            &mut b.silent
        }),
        552 => dispatch_bool_prop(cpu, slot, is_put, p_disp_params, p_var_result, |b| {
            &mut b.register_as_browser
        }),
        553 => dispatch_bool_prop(cpu, slot, is_put, p_disp_params, p_var_result, |b| {
            &mut b.register_as_drop_target
        }),
        554 => dispatch_bool_prop(cpu, slot, is_put, p_disp_params, p_var_result, |b| {
            &mut b.theater_mode
        }),
        555 => dispatch_bool_prop(cpu, slot, is_put, p_disp_params, p_var_result, |b| {
            &mut b.address_bar
        }),
        556 => dispatch_bool_prop(cpu, slot, is_put, p_disp_params, p_var_result, |b| {
            &mut b.resizable
        }),
        _ => {
            cpu.bus.log_string(&format!(
                "shdocvw: IDispatch::Invoke unknown dispid {dispid} flags={flags:#x}"
            ));
            Some(DISP_E_MEMBERNOTFOUND)
        }
    }
}

fn dispatch_bool_prop(
    cpu: &mut Cpu,
    slot: usize,
    is_put: bool,
    p_disp_params: u32,
    p_var_result: u32,
    field: fn(&mut WebBrowser) -> &mut bool,
) -> Option<u32> {
    if is_put {
        let v = match put_value(cpu, p_disp_params, VT_BOOL) {
            Ok(v) => v != 0,
            Err(hr) => return Some(hr),
        };
        if let Some(b) = browser(cpu, slot) {
            *field(b) = v;
        }
        Some(S_OK)
    } else {
        let v = browser(cpu, slot).is_some_and(|b| *field(b));
        Some(write_var_result_bool(cpu, p_var_result, v))
    }
}

// --- IWebBrowser / IWebBrowserApp / IWebBrowser2 ---

fn wb_noop_ok(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}

fn wb_notimpl(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(E_NOTIMPL)
}

fn wb_notimpl_logged(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    cpu.bus
        .log_string("shdocvw: unimplemented WebBrowser method called");
    Some(E_NOTIMPL)
}

fn wb_get_document(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    cpu.bus.guest_write_32(args[1], 0);
    if browser(cpu, slot).is_some_and(|b| b.ready_state == 0) {
        return Some(S_OK);
    }
    cpu.bus
        .log_string("shdocvw: get_Document not implemented after navigation");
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
        let next_pos = b.history_pos - 1;
        b.history.get(next_pos).cloned().map(|u| (u, next_pos))
    };
    if let Some((url, pos)) = target {
        return navigate_to_inner(cpu, slot, &url, false, false, Some(pos));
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
        let next_pos = b.history_pos + 1;
        b.history.get(next_pos).cloned().map(|u| (u, next_pos))
    };
    if let Some((url, pos)) = target {
        return navigate_to_inner(cpu, slot, &url, false, false, Some(pos));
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

/// The title of the page that is open, or its address without one.
fn location_name(cpu: &mut Cpu, slot: usize) -> String {
    browser(cpu, slot)
        .map(|b| match b.title.as_str() {
            "" => b.url.clone(),
            title => title.to_string(),
        })
        .unwrap_or_default()
}

fn wb_get_location_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let title = location_name(cpu, slot);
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
    let cp = super::nls::ansi(cpu);
    let url = browser(cpu, slot)
        .map(|b| format_location_url(&b.url, cp))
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

fn split_fragment(url: &str) -> (&str, Option<&str>) {
    match url.find('#') {
        Some(idx) => {
            let frag = &url[idx + 1..];
            (&url[..idx], if frag.is_empty() { None } else { Some(frag) })
        }
        None => (url, None),
    }
}

fn read_local_file(cpu: &mut Cpu, win_path: &str) -> Result<Vec<u8>, u32> {
    let units: Vec<u16> = win_path.encode_utf16().collect();
    let ansi = crate::dosstr::from_bytes(&super::kernel32::wide_to_ansi(cpu, &units));
    super::kernel32::files::read_whole(cpu, &ansi)
}

fn emulated_clock(cpu: &mut Cpu) -> script::Clock {
    let now = super::kernel32::time::now(cpu);
    clock_from_epoch_ms(now.and_utc().timestamp_millis())
}

fn clock_from_epoch_ms(ms: i64) -> script::Clock {
    script::Clock::from_epoch_ms(ms).unwrap_or_default()
}

fn navigate_to(cpu: &mut Cpu, slot: usize, raw_url: &str, push_history: bool) -> Option<u32> {
    navigate_to_inner(cpu, slot, raw_url, push_history, false, None)
}

fn navigate_to_inner(
    cpu: &mut Cpu,
    slot: usize,
    raw_url: &str,
    push_history: bool,
    focus_hwnd: bool,
    target_history_pos: Option<usize>,
) -> Option<u32> {
    let base_url = browser(cpu, slot)
        .map(|b| b.url.clone())
        .unwrap_or_default();
    let cp = super::nls::ansi(cpu);
    let resolved = resolve_url(&base_url, raw_url, cp);
    if resolved.to_ascii_lowercase().starts_with("javascript:") {
        if focus_hwnd && let Some(hwnd) = browser(cpu, slot).map(|b| b.hwnd).filter(|&h| h != 0) {
            return task::start(cpu, task::SHDOCVW, vec![K_MOVE, hwnd, SW_SHOW, 2], 0);
        }
        return Some(S_OK);
    }

    // Same-document fragment navigation: scroll directly without reloading.
    // Refresh, which neither adds to the history nor moves in it, reloads.
    let (new_doc, new_frag) = split_fragment(&resolved);
    let (cur_doc, _) = split_fragment(&base_url);
    let jump = resolved.contains('#')
        && (push_history || target_history_pos.is_some())
        && !cur_doc.is_empty()
        && new_doc.eq_ignore_ascii_case(cur_doc)
        && browser(cpu, slot).is_some_and(|b| b.doc.is_some() || b.saved_html.is_some());
    if jump {
        let hwnd = browser(cpu, slot).map_or(0, |b| b.hwnd);
        if let Some(b) = browser(cpu, slot) {
            if new_frag.is_none() {
                b.scroll_x = 0;
                b.scroll_y = 0;
            }
            b.pending_anchor = new_frag.map(String::from);
            b.url = match new_frag {
                Some(_) => resolved.clone(),
                None => new_doc.to_string(),
            };
            record_history(b, push_history, target_history_pos);
        }
        if hwnd != 0 {
            ensure_layout(cpu, slot, hwnd);
            return task::start(
                cpu,
                task::SHDOCVW,
                vec![K_SCROLL_UPDATE, slot as u32, hwnd, 1, focus_hwnd as u32],
                128,
            );
        }
        return Some(S_OK);
    }

    let (hwnd, v2_count, sinks) = {
        let Some(b) = browser(cpu, slot) else {
            return Some(S_OK);
        };
        b.pending_nav_url = resolved;
        b.pending_nav_push_history = push_history;
        b.pending_nav_history_pos = target_history_pos;
        let v2: Vec<u32> = b
            .sinks_events2
            .iter()
            .copied()
            .filter(|&s| s != 0)
            .collect();
        let v1: Vec<u32> = b.sinks_events.iter().copied().filter(|&s| s != 0).collect();
        let v2_count = v2.len();
        let mut all = v2;
        all.extend(v1);
        (b.hwnd, v2_count, all)
    };

    if sinks.is_empty() {
        finish_navigate(cpu, slot);
        if hwnd == 0 {
            return Some(S_OK);
        }
        let vars = vec![
            K_NAV_EVENTS,
            slot as u32,
            hwnd,
            0,
            0,
            0,
            1,
            focus_hwnd as u32,
        ];
        return task::start(cpu, task::SHDOCVW, vars, 320);
    }

    // K_NAV_EVENTS layout:
    // var(1)=slot, var(2)=hwnd, var(3)=phase, var(4)=prev_bstr,
    // var(5)=v2_count, var(6)=loaded_flag (0=before_nav, 1=post_nav),
    // var(7)=focus_first, var(8..)=sinks (v2 then v1).
    let mut vars = vec![
        K_NAV_EVENTS,
        slot as u32,
        hwnd,
        0,
        0,
        v2_count as u32,
        0,
        focus_hwnd as u32,
    ];
    vars.extend(sinks);
    task::start(cpu, task::SHDOCVW, vars, 320)
}

/// Bring `b`'s history in line with its new address: at `target`, where
/// GoBack and GoForward go, or in an entry after the current one if `push`.
fn record_history(b: &mut WebBrowser, push: bool, target: Option<usize>) {
    if let Some(pos) = target {
        if pos < b.history.len() {
            b.history_pos = pos;
        }
        return;
    }
    if !push {
        return;
    }
    b.history.truncate(b.history_pos + 1);
    if b.history.last() != Some(&b.url) {
        b.history.push(b.url.clone());
        if b.history.len() > MAX_HISTORY {
            let drop = b.history.len() - MAX_HISTORY;
            b.history.drain(0..drop);
        }
    }
    b.history_pos = b.history.len() - 1;
}

fn finish_navigate(cpu: &mut Cpu, slot: usize) {
    let (resolved, push_history, target_pos, hwnd) = match browser(cpu, slot) {
        Some(b) => (
            b.pending_nav_url.clone(),
            b.pending_nav_push_history,
            b.pending_nav_history_pos.take(),
            b.hwnd,
        ),
        None => return,
    };
    if hwnd != 0 {
        user32::message::kill_timer(cpu, &[hwnd, REFRESH_TIMER_ID]);
    }
    let (doc_url, frag) = split_fragment(&resolved);
    let doc_url = doc_url.to_string();
    let frag = frag.map(String::from);

    load_document(cpu, slot, &doc_url);

    let refresh_info = {
        let Some(b) = browser(cpu, slot) else {
            return;
        };
        b.url = resolved;
        record_history(b, push_history, target_pos);
        b.pending_anchor = frag;
        b.ready_state = 4; // READYSTATE_COMPLETE
        b.scroll_x = 0;
        b.scroll_y = 0;
        b.layout = None;
        b.layout_width = 0;
        b.last_vscroll = None;
        b.last_hscroll = None;
        if let Some((secs, target)) = b.doc.as_ref().and_then(|d| d.refresh.clone()) {
            let ms = secs.min(3600).saturating_mul(1000).max(50);
            // With a fragment, the address would only scroll the page.
            b.refresh_url = Some(if target.is_empty() { doc_url } else { target });
            b.refresh_delay_ms = ms;
            Some(ms)
        } else {
            b.refresh_url = None;
            b.refresh_delay_ms = 0;
            None
        }
    };

    if hwnd != 0
        && let Some(ms) = refresh_info
    {
        user32::message::set_timer(cpu, &[hwnd, REFRESH_TIMER_ID, ms, 0]);
    }
}

fn load_document(cpu: &mut Cpu, slot: usize, url: &str) {
    let lower = url.to_ascii_lowercase();
    let default_cp = super::nls::ansi(cpu);
    let (raw_html, base_dir): (Vec<u8>, String) = if url.is_empty() || lower == "about:blank" {
        (
            b"<html><body bgcolor=\"#ffffff\"></body></html>".to_vec(),
            String::new(),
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
        (page.into_bytes(), String::new())
    } else {
        let win_path = url_to_win_path(url, default_cp);
        let dir = parent_dir(&win_path);
        match read_local_file(cpu, &win_path) {
            Ok(bytes) => (bytes, dir),
            Err(_) => {
                let page = format!(
                    "<html><body bgcolor=\"#ffffff\"><font face=\"Arial\" size=\"2\">\
                     Cannot open: {}</font></body></html>",
                    escape_html(&win_path)
                );
                (page.into_bytes(), String::new())
            }
        }
    };

    let clock = emulated_clock(cpu);
    let mut files = Vec::new();
    let doc = read_page(cpu, &raw_html, &base_dir, default_cp, clock, &mut files);
    let mut frames = Frames::default();
    let targets = frames_of(&doc, url, default_cp);
    load_frames(cpu, targets, default_cp, clock, &mut files, &mut frames);
    let images = decode_images(&files);

    clear_owned_fonts(cpu, slot);

    if let Some(b) = browser(cpu, slot) {
        b.title = doc.title.clone();
        b.saved_html = Some(raw_html);
        b.saved_base_dir = base_dir;
        b.saved_code_page = default_cp.number();
        b.saved_clock_ms = clock.epoch_ms;
        b.saved_resources = files;
        b.frame_urls = frames.urls;
        b.doc = Some(doc);
        b.frame_docs = frames.docs;
        b.images = images;
        b.layout = None;
        b.layout_width = 0;
    }
}

/// A file that a page was made of: its key (`resource_key`) and its bytes.
type Resource = (String, Vec<u8>);

/// The key that a page's file is kept under: its kind (`script` or `img`,
/// with the file's path, or `frame` or `clock`, with the frame's key),
/// without case.
fn resource_key(kind: &str, name: &str) -> String {
    format!("{kind}:{}", name.to_ascii_lowercase())
}

/// The bytes of the file at `path`, read from the disk unless `resources`
/// has them, and kept there.
fn load_resource<'a>(
    cpu: &mut Cpu,
    resources: &'a mut Vec<Resource>,
    kind: &str,
    path: &str,
) -> Option<&'a [u8]> {
    let key = resource_key(kind, path);
    let at = match resources.iter().position(|(k, _)| *k == key) {
        Some(at) => at,
        None => {
            let bytes = read_local_file(cpu, path).ok()?;
            resources.push((key, bytes));
            resources.len() - 1
        }
    };
    Some(resources[at].1.as_slice())
}

/// Parse a page whose relative addresses resolve against the folder `dir`,
/// empty when the page isn't a file. `load` gives the bytes of the script at
/// a path. The addresses of the page's pictures become their files' paths,
/// so the same name in two folders stays two pictures.
fn parse_page(
    bytes: &[u8],
    dir: &str,
    cp: super::nls::CodePage,
    clock: script::Clock,
    mut load: impl FnMut(&str) -> Option<Vec<u8>>,
) -> html::Document {
    let (text, code_page, charset) = html::decode_bytes_cp(bytes, cp);
    let mut scripts = Vec::new();
    let mut doc = html::parse_with_clock(&text, clock, |src| {
        if dir.is_empty() {
            return None;
        }
        let path = resolve_local_path(dir, src, cp);
        let script = load(&path)?;
        let key = resource_key("script", &path);
        if !scripts.contains(&key) {
            scripts.push(key);
        }
        Some(html::decode_bytes_cp(&script, cp).0)
    });
    doc.code_page = code_page;
    doc.charset = charset;
    doc.scripts = scripts;
    if !dir.is_empty() {
        visit_image_refs(&mut doc, &mut |src: &mut String| {
            *src = resolve_local_path(dir, src, cp);
        });
    }
    doc
}

/// Parse a page as `parse_page` does, with its scripts and pictures read
/// from the disk into `resources`.
fn read_page(
    cpu: &mut Cpu,
    bytes: &[u8],
    dir: &str,
    cp: super::nls::CodePage,
    clock: script::Clock,
    resources: &mut Vec<Resource>,
) -> html::Document {
    let mut doc = parse_page(bytes, dir, cp, clock, |path| {
        load_resource(cpu, resources, "script", path).map(<[u8]>::to_vec)
    });
    for w in &doc.script_warnings {
        cpu.bus.log_string(w);
    }
    if !dir.is_empty() {
        visit_image_refs(&mut doc, &mut |path: &mut String| {
            load_resource(cpu, resources, "img", path);
        });
    }
    doc
}

/// The pictures among `resources`, decoded, by path.
fn decode_images(resources: &[Resource]) -> HashMap<String, render::DecodedImage> {
    resources
        .iter()
        .filter_map(|(key, bytes)| {
            let path = key.strip_prefix("img:")?;
            Some((path.to_string(), render::decode_image(bytes)?))
        })
        .collect()
}

/// The pages that frames show, by the frame's key, and their addresses.
#[derive(Default)]
struct Frames {
    docs: HashMap<String, html::Document>,
    urls: Vec<(String, String)>,
}

/// Read the pages of `targets`, each a frame's key and the address to show
/// in it, into `frames`. Where such a page is a frameset itself, its frames
/// follow. A frame that `frames` has keeps its page.
fn load_frames(
    cpu: &mut Cpu,
    targets: Vec<(String, String)>,
    cp: super::nls::CodePage,
    clock: script::Clock,
    resources: &mut Vec<Resource>,
    frames: &mut Frames,
) {
    let mut queue = VecDeque::from(targets);
    while let Some((key, url)) = queue.pop_front() {
        if frames.docs.contains_key(&key) || frames.docs.len() >= MAX_FRAMES {
            continue;
        }
        let (bytes, dir, stored_url) = read_frame_page(cpu, &url);
        let doc = read_page(cpu, &bytes, &dir, cp, clock, resources);
        queue.extend(frames_of(&doc, &stored_url, cp));
        resources.push((resource_key("frame", &key), bytes));
        frames.urls.push((key.clone(), stored_url));
        frames.docs.insert(key, doc);
    }
}

/// The page a frame shows for `url`: its bytes, the folder its relative
/// addresses resolve against (empty when it isn't a file) and the address the
/// frame keeps. A frame always gets a page, so that a link that targets it
/// finds it: blank without an address, and a notice for a file that can't be
/// read or a network address.
fn read_frame_page(cpu: &mut Cpu, url: &str) -> (Vec<u8>, String, String) {
    let (doc_url, _) = split_fragment(url);
    let lower = doc_url.to_ascii_lowercase();
    if doc_url.is_empty() || lower.starts_with("about:") || lower.starts_with("javascript:") {
        return (
            b"<html><body bgcolor=\"#ffffff\"></body></html>".to_vec(),
            String::new(),
            doc_url.to_string(),
        );
    }
    if lower.starts_with("http:")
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
            escape_html(doc_url)
        );
        return (page.into_bytes(), String::new(), doc_url.to_string());
    }
    let win_path = url_to_win_path(doc_url, super::nls::ansi(cpu));
    let dir = parent_dir(&win_path);
    let bytes = read_local_file(cpu, &win_path).unwrap_or_else(|_| {
        format!(
            "<html><body bgcolor=\"#ffffff\"><font face=\"Arial\" size=\"2\">\
             Cannot open: {}</font></body></html>",
            escape_html(&win_path)
        )
        .into_bytes()
    });
    (bytes, dir, win_path)
}

/// Navigate a single frame inside a `<frameset>` without replacing the
/// surrounding frameset.
fn navigate_frame(cpu: &mut Cpu, slot: usize, dest_key: &str, resolved_url: &str) {
    let cp = super::nls::ansi(cpu);
    let clock = emulated_clock(cpu);
    let key = dest_key.to_ascii_lowercase();
    let Some(mut frames) = browser(cpu, slot).map(|b| {
        let mut frames = Frames {
            docs: std::mem::take(&mut b.frame_docs),
            urls: std::mem::take(&mut b.frame_urls),
        };
        // Where the page that goes is a frameset, its frames go too.
        frames.docs.remove(&key);
        let shown = b
            .doc
            .as_ref()
            .map(|doc| frames_shown(doc, &frames.docs))
            .unwrap_or_default();
        frames.docs.retain(|k, _| shown.contains(k));
        frames.urls.retain(|(k, _)| shown.contains(k));
        frames
    }) else {
        return;
    };
    // The page's files are read again, as the program may have changed them.
    let mut fresh = Vec::new();
    let targets = vec![(key, resolved_url.to_string())];
    load_frames(cpu, targets, cp, clock, &mut fresh, &mut frames);
    let images = decode_images(&fresh);
    // The time these pages' scripts saw, for `rebuild_from_saved`: it is
    // later than the one the frameset was read at.
    let times: Vec<Resource> = fresh
        .iter()
        .filter_map(|(key, _)| key.strip_prefix("frame:"))
        .map(|key| {
            let ms = clock.epoch_ms.to_le_bytes().to_vec();
            (resource_key("clock", key), ms)
        })
        .collect();
    fresh.extend(times);
    if let Some(b) = browser(cpu, slot) {
        b.frame_docs = frames.docs;
        b.frame_urls = frames.urls;
        b.images.extend(images);
        for (key, bytes) in fresh {
            if let Some(kept) = b.saved_resources.iter_mut().find(|(k, _)| *k == key) {
                kept.1 = bytes;
            } else {
                b.saved_resources.push((key, bytes));
            }
        }
        drop_unused_resources(b);
        b.layout = None;
        b.layout_width = 0;
    }
}

/// The keys of the frames that `doc` shows with the pages in `docs`, those
/// in a frame's own frameset included. Frames without a page are left out.
fn frames_shown(doc: &html::Document, docs: &HashMap<String, html::Document>) -> HashSet<String> {
    let mut shown = HashSet::new();
    let mut pages = vec![doc];
    while let Some(page) = pages.pop() {
        for (key, _) in frame_srcs(page) {
            if let Some(page) = docs.get(&key)
                && shown.insert(key)
            {
                pages.push(page);
            }
        }
    }
    shown
}

/// Drop the files and pictures that no page `b` shows uses any more.
fn drop_unused_resources(b: &mut WebBrowser) {
    let mut used: HashSet<String> = b
        .frame_docs
        .keys()
        .flat_map(|key| [resource_key("frame", key), resource_key("clock", key)])
        .collect();
    for doc in b.doc.iter_mut().chain(b.frame_docs.values_mut()) {
        used.extend(doc.scripts.iter().cloned());
        visit_image_refs(doc, &mut |path: &mut String| {
            used.insert(resource_key("img", path));
        });
    }
    b.saved_resources.retain(|(key, _)| used.contains(key));
    b.images
        .retain(|path, _| used.contains(&resource_key("img", path)));
}

/// Rebuild `doc`, `frame_docs`, and `images` solely from persisted save-state
/// bytes (zero disk I/O).
fn rebuild_from_saved(cpu: &mut Cpu, slot: usize) {
    let (raw_html, base_dir, cp_num, clock_ms, resources, frame_urls) = match browser(cpu, slot) {
        Some(b) => match &b.saved_html {
            Some(h) => (
                h.clone(),
                b.saved_base_dir.clone(),
                b.saved_code_page,
                b.saved_clock_ms,
                b.saved_resources.clone(),
                b.frame_urls.clone(),
            ),
            None => return,
        },
        None => return,
    };
    let cp = super::nls::CodePage::by_number(cp_num).unwrap_or_else(|| super::nls::ansi(cpu));
    let clock = clock_from_epoch_ms(clock_ms);
    let kept = |key: &str| -> Option<Vec<u8>> {
        let (_, bytes) = resources.iter().find(|(k, _)| k == key)?;
        Some(bytes.clone())
    };
    let script = |path: &str| kept(&resource_key("script", path));
    let doc = parse_page(&raw_html, &base_dir, cp, clock, script);
    let mut frame_docs = HashMap::new();
    for (key, url) in &frame_urls {
        if let Some(bytes) = kept(&resource_key("frame", key)) {
            let clock = kept(&resource_key("clock", key))
                .and_then(|ms| ms.try_into().ok())
                .map_or(clock, |ms: [u8; 8]| {
                    clock_from_epoch_ms(i64::from_le_bytes(ms))
                });
            let frame = parse_page(&bytes, &parent_dir(url), cp, clock, script);
            frame_docs.insert(key.clone(), frame);
        }
    }
    let images = decode_images(&resources);

    clear_owned_fonts(cpu, slot);

    if let Some(b) = browser(cpu, slot) {
        b.doc = Some(doc);
        b.frame_docs = frame_docs;
        b.images = images;
        b.layout = None;
        b.layout_width = 0;
    }
}

fn clear_owned_fonts(cpu: &mut Cpu, slot: usize) {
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
}

fn frame_key_of(el: &html::Element) -> Option<String> {
    if let Some(name) = el.attr("name")
        && !name.is_empty()
    {
        return Some(name.to_ascii_lowercase());
    }
    el.attr("src")
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
}

/// The key and `src` (empty without one) of each frame that has a key.
fn collect_frame_srcs(nodes: &[html::Node], out: &mut Vec<(String, String)>) {
    for n in nodes {
        if let html::Node::Element(el) = n {
            if el.tag == "frame"
                && let Some(key) = frame_key_of(el)
            {
                out.push((key, el.attr("src").unwrap_or_default().to_string()));
            } else if el.tag == "frameset" {
                collect_frame_srcs(&el.children, out);
            }
        }
    }
}

/// The key and `src` of each frame in the frameset that `doc` is, or none.
fn frame_srcs(doc: &html::Document) -> Vec<(String, String)> {
    let mut frames = Vec::new();
    if let Some(fs) = render::find_frameset(&doc.nodes) {
        collect_frame_srcs(&fs.children, &mut frames);
    }
    frames
}

/// The key of each frame in the frameset that `doc`, the page at `url`, is,
/// and the address it shows, empty without one.
fn frames_of(doc: &html::Document, url: &str, cp: super::nls::CodePage) -> Vec<(String, String)> {
    let mut frames = frame_srcs(doc);
    for (_, src) in &mut frames {
        *src = match src.trim() {
            "" => String::new(),
            src => resolve_url(url, src, cp),
        };
    }
    frames
}

/// Lay out either a `<frameset>` document or a normal HTML document.
#[allow(clippy::too_many_arguments)]
fn layout_browser_doc(
    cpu: &mut Cpu,
    hdc: u32,
    doc: &html::Document,
    frame_docs: &HashMap<String, html::Document>,
    images: &HashMap<String, render::DecodedImage>,
    fonts: &mut HashMap<render::FontSpec, u32>,
    vw: i32,
    vh: i32,
) -> render::Layout {
    if let Some(fs) = render::find_frameset(&doc.nodes) {
        let mut combined = render::Layout {
            width: vw.max(1),
            height: vh.max(1),
            ..render::Layout::default()
        };
        layout_frameset_rec(
            cpu,
            hdc,
            fs,
            frame_docs,
            images,
            fonts,
            Rect::sized(0, 0, vw.max(1), vh.max(1)),
            &mut combined,
            0,
            &mut Vec::new(),
        );
        return combined;
    }
    render::layout_document(cpu, hdc, doc, images, fonts, vw)
}

/// The places in `area` that the frameset `fs` has for its frames, row by
/// row (HTML 4.01, 16.2.1). Without `rows` or `cols` there is one of them.
fn frame_rects(fs: &html::Element, area: Rect) -> impl Iterator<Item = Rect> {
    let tracks = |attr: &str, start: i32, total: i32| -> Vec<(i32, i32)> {
        let sizes = render::parse_frame_sizes(fs.attr(attr).unwrap_or("*"), total);
        let mut next = start;
        sizes
            .into_iter()
            .map(|size| {
                let at = next;
                next += size;
                (at, size)
            })
            .collect()
    };
    let cols = tracks("cols", area.left, area.width());
    let rows = tracks("rows", area.top, area.height());
    // A page can name more places than it has frames, so each is made only
    // when a frame asks for it.
    rows.into_iter().flat_map(move |(top, h)| {
        let cols = cols.clone();
        cols.into_iter()
            .map(move |(left, w)| Rect::sized(left, top, w, h))
    })
}

/// Lay out the frames of `fs` in `area`. `open` holds the frames whose pages
/// the frameset is in, outermost first: none shows inside itself.
#[allow(clippy::too_many_arguments)]
fn layout_frameset_rec(
    cpu: &mut Cpu,
    hdc: u32,
    fs: &html::Element,
    frame_docs: &HashMap<String, html::Document>,
    images: &HashMap<String, render::DecodedImage>,
    fonts: &mut HashMap<render::FontSpec, u32>,
    area: Rect,
    out: &mut render::Layout,
    depth: usize,
    open: &mut Vec<String>,
) {
    if depth > 8 {
        return;
    }
    let children: Vec<&html::Element> = fs
        .children
        .iter()
        .filter_map(|n| match n {
            html::Node::Element(e) if matches!(e.tag.as_str(), "frame" | "frameset") => Some(e),
            _ => None,
        })
        .collect();
    for (child, sub_rect) in children.into_iter().zip(frame_rects(fs, area)) {
        if child.tag == "frameset" {
            layout_frameset_rec(
                cpu,
                hdc,
                child,
                frame_docs,
                images,
                fonts,
                sub_rect,
                out,
                depth + 1,
                open,
            );
        } else if let Some(fkey) = frame_key_of(child)
            && let Some(fdoc) = frame_docs.get(&fkey)
            && !open.contains(&fkey)
        {
            out.items.push(render::DrawItem::FillRect {
                x: sub_rect.left,
                y: sub_rect.top,
                w: sub_rect.width(),
                h: sub_rect.height(),
                color: fdoc.body_bgcolor,
            });
            if let Some(bg) = &fdoc.body_background {
                out.items.push(render::DrawItem::TileImage {
                    x: sub_rect.left,
                    y: sub_rect.top,
                    w: sub_rect.width(),
                    h: sub_rect.height(),
                    src: bg.clone(),
                });
            }
            if let Some(nested) = render::find_frameset(&fdoc.nodes) {
                if open.len() < MAX_FRAME_PAGES {
                    open.push(fkey);
                    layout_frameset_rec(
                        cpu,
                        hdc,
                        nested,
                        frame_docs,
                        images,
                        fonts,
                        sub_rect,
                        out,
                        depth + 1,
                        open,
                    );
                    open.pop();
                }
                continue;
            }
            let sub_layout =
                render::layout_document(cpu, hdc, fdoc, images, fonts, sub_rect.width());
            let shifted = render::shift_layout(&sub_layout, sub_rect.left, sub_rect.top, &fkey);
            out.width = out.width.max(sub_rect.left + sub_layout.width);
            out.height = out.height.max(sub_rect.top + sub_layout.height);
            out.items.extend(shifted.items);
            out.links.extend(shifted.links);
            out.anchors.extend(shifted.anchors);
        }
    }
}

/// Ensure `b.doc` and `b.layout` are up to date for `hwnd` before handling
/// scroll, keyboard, or mouse input (so restored save states and resized
/// windows never clamp scroll positions to 0 or miss clicks).
fn ensure_layout(cpu: &mut Cpu, slot: usize, hwnd: u32) {
    let need_doc = browser(cpu, slot).is_some_and(|b| b.doc.is_none() && b.saved_html.is_some());
    if need_doc {
        rebuild_from_saved(cpu, slot);
    }
    let (vw, vh) = client_size(cpu, hwnd);
    if vw <= 0 {
        return;
    }
    let need_layout = browser(cpu, slot)
        .is_some_and(|b| b.doc.is_some() && (b.layout.is_none() || b.layout_width != vw));
    if !need_layout {
        return;
    }
    let hdc = user32::paint::get_dc(cpu, &[hwnd]).unwrap_or(0);
    if hdc == 0 {
        return;
    }
    let taken = browser(cpu, slot).map(|b| {
        (
            std::mem::take(&mut b.doc),
            std::mem::take(&mut b.frame_docs),
            std::mem::take(&mut b.images),
            std::mem::take(&mut b.fonts),
            b.pending_anchor.take(),
        )
    });
    if let Some((Some(doc), frame_docs, images, mut fonts, pending_anchor)) = taken {
        let layout = layout_browser_doc(cpu, hdc, &doc, &frame_docs, &images, &mut fonts, vw, vh);
        let anchor_y = pending_anchor.as_deref().and_then(|a| layout.anchor_y(a));
        let mut owned: Vec<u32> = fonts.values().copied().collect();
        owned.sort_unstable();
        if let Some(b) = browser(cpu, slot) {
            if let Some(ay) = anchor_y {
                let max_y = (layout.height - vh).max(0);
                b.scroll_y = ay.clamp(0, max_y);
            }
            b.doc = Some(doc);
            b.frame_docs = frame_docs;
            b.images = images;
            b.fonts = fonts;
            b.owned_fonts = owned;
            b.layout = Some(layout);
            b.layout_width = vw;
        }
    }
    user32::paint::release_dc(cpu, &[hwnd, hdc]);
}

/// Give each address of a picture in `doc` to `visit`, in document order.
fn visit_image_refs(doc: &mut html::Document, visit: &mut impl FnMut(&mut String)) {
    fn visit_nodes(nodes: &mut [html::Node], visit: &mut impl FnMut(&mut String)) {
        for n in nodes {
            if let html::Node::Element(el) = n {
                let img = el.tag == "img";
                for (name, value) in &mut el.attrs {
                    let picture = name == "background" || (img && name == "src");
                    if picture && !value.is_empty() {
                        visit(value);
                    }
                }
                visit_nodes(&mut el.children, visit);
            }
        }
    }
    if let Some(bg) = &mut doc.body_background {
        visit(bg);
    }
    visit_nodes(&mut doc.nodes, visit);
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Resolve `href` relative to `base_url`, preserving `#fragment`.
pub(crate) fn resolve_url(base_url: &str, href: &str, cp: super::nls::CodePage) -> String {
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
    let (no_frag, frag) = split_fragment(trimmed);
    if no_frag.is_empty() {
        // `#` alone stays in the address: it goes to the top of the page
        // that is open, where the address without it would reload it.
        let (base_doc, _) = split_fragment(base_url);
        return format!("{base_doc}#{}", frag.unwrap_or_default());
    }
    let base_win = url_to_win_path(base_url, cp);
    let dir = parent_dir(&base_win);
    let resolved_path = resolve_local_path(&dir, no_frag, cp);
    match frag {
        Some(f) => format!("{resolved_path}#{f}"),
        None => resolved_path,
    }
}

/// Format a stored URL or Windows local path as an Internet Explorer 5
/// `LocationURL` (`file:///C:/...` with space/special/non-ASCII bytes
/// percent-encoded in the system ANSI code page `cp`, matching Windows 98 SE
/// `probe-webbrowser` where `Straße.htm` -> `file:///C:/WBPROBE/Stra%DFe.htm`).
pub(crate) fn format_location_url(url: &str, cp: super::nls::CodePage) -> String {
    if url.is_empty() {
        return String::new();
    }
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("ftp:")
        || lower.starts_with("about:")
        || lower.starts_with("file:")
        || lower.starts_with("mailto:")
        || lower.starts_with("javascript:")
    {
        return url.to_string();
    }
    if url.len() >= 2 && url.as_bytes()[1] == b':' {
        let (path_part, frag) = split_fragment(url);
        let mut out = String::from("file:///");
        for (i, ch) in path_part.chars().enumerate() {
            if ch == '\\' {
                out.push('/');
            } else if i == 1 && ch == ':' {
                out.push(':');
            } else if ch == ' ' || ch == '%' || ch == '#' || ch == '?' || (ch as u32) < 0x20 {
                out.push_str(&format!("%{:02X}", ch as u32));
            } else if !ch.is_ascii() {
                let mut u16_buf = [0u16; 2];
                let units = ch.encode_utf16(&mut u16_buf);
                for b in cp.encode(units) {
                    out.push_str(&format!("%{b:02X}"));
                }
            } else {
                out.push(ch);
            }
        }
        if let Some(f) = frag {
            out.push('#');
            out.push_str(f);
        }
        return out;
    }
    url.to_string()
}

fn url_to_win_path(url: &str, cp: super::nls::CodePage) -> String {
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
    percent_decode(stripped, cp).replace('/', "\\")
}

/// `s` with its `%XX` escapes replaced by the characters they stand for:
/// UTF-8 where a run of escapes is that, else the system ANSI code page `cp`,
/// in which `format_location_url` writes them.
fn percent_decode(s: &str, cp: super::nls::CodePage) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let mut run = Vec::new();
        while let [b'%', hi, lo, ..] = rest.as_bytes()
            && let (Some(hi), Some(lo)) = (hex_val(*hi), hex_val(*lo))
        {
            run.push((hi << 4) | lo);
            rest = &rest[3..];
        }
        if run.is_empty() {
            out.push('%');
            rest = &rest[1..];
            continue;
        }
        match std::str::from_utf8(&run) {
            Ok(text) => out.push_str(text),
            Err(_) => out.push_str(&String::from_utf16_lossy(&cp.decode(&run))),
        }
    }
    out.push_str(rest);
    out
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

pub(crate) fn resolve_local_path(base_dir: &str, rel: &str, cp: super::nls::CodePage) -> String {
    let trimmed = rel.trim();
    if trimmed
        .as_bytes()
        .get(..5)
        .is_some_and(|b| b.eq_ignore_ascii_case(b"file:"))
    {
        return url_to_win_path(trimmed, cp);
    }
    let rel = trimmed.split('#').next().unwrap_or("");
    let rel = rel.split('?').next().unwrap_or("");
    let rel = percent_decode(rel, cp);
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
            user32::message::kill_timer(cpu, &[hwnd, REFRESH_TIMER_ID]);
            if let Some(slot) = browser_by_hwnd(cpu, hwnd)
                && let Some(b) = browser(cpu, slot)
            {
                b.hwnd = 0;
            }
            Some(0)
        }
        WM_TIMER => {
            if wp == REFRESH_TIMER_ID
                && let Some(slot) = browser_by_hwnd(cpu, hwnd)
            {
                user32::message::kill_timer(cpu, &[hwnd, REFRESH_TIMER_ID]);
                let target = browser(cpu, slot).and_then(|b| b.refresh_url.take());
                if let Some(url) = target {
                    return navigate_to(cpu, slot, &url, true);
                }
                return Some(0);
            }
            defwnd::def_window_proc(cpu, args)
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
            ensure_layout(cpu, slot, hwnd);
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
            ensure_layout(cpu, slot, hwnd);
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
            ensure_layout(cpu, slot, hwnd);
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
            ensure_layout(cpu, slot, hwnd);
            let (vw, vh) = client_size(cpu, hwnd);
            if wp == VK_BACK {
                let target = {
                    let Some(b) = browser(cpu, slot) else {
                        return Some(0);
                    };
                    if b.history_pos > 0 {
                        let next_pos = b.history_pos - 1;
                        b.history.get(next_pos).cloned().map(|u| (u, next_pos))
                    } else {
                        None
                    }
                };
                if let Some((url, pos)) = target {
                    return navigate_to_inner(cpu, slot, &url, false, false, Some(pos));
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
                ensure_layout(cpu, slot, hwnd);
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
            ensure_layout(cpu, slot, hwnd);
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = (lp >> 16) as i16 as i32;
            let clicked = browser(cpu, slot).and_then(|b| {
                b.layout
                    .as_ref()?
                    .link_at(x + b.scroll_x, y + b.scroll_y)
                    .map(|l| (l.href.clone(), l.target.clone(), l.source_frame.clone()))
            });
            if let Some((href, target, source_frame)) = clicked {
                if !source_frame.is_empty() {
                    let t_lower = target.trim().to_ascii_lowercase();
                    let frame_base = browser(cpu, slot)
                        .and_then(|b| {
                            b.frame_urls
                                .iter()
                                .find(|(k, _)| *k == source_frame)
                                .map(|(_, u)| u.clone())
                        })
                        .unwrap_or_else(|| {
                            browser(cpu, slot)
                                .map(|b| b.url.clone())
                                .unwrap_or_default()
                        });
                    let cp = super::nls::ansi(cpu);
                    let resolved = resolve_url(&frame_base, &href, cp);
                    if resolved.to_ascii_lowercase().starts_with("javascript:") {
                        return task::start(cpu, task::SHDOCVW, vec![K_MOVE, hwnd, SW_SHOW, 2], 0);
                    }
                    if !matches!(t_lower.as_str(), "_top" | "_parent" | "_blank") {
                        let dest_key = if !t_lower.is_empty() && t_lower != "_self" {
                            t_lower
                        } else {
                            source_frame.clone()
                        };
                        let has_dest = browser(cpu, slot)
                            .is_some_and(|b| b.frame_docs.contains_key(&dest_key));
                        if has_dest {
                            let (new_doc, new_frag) = split_fragment(&resolved);
                            let (cur_doc, _) = split_fragment(&frame_base);
                            let jump = dest_key == source_frame
                                && resolved.contains('#')
                                && new_doc.eq_ignore_ascii_case(cur_doc);
                            let anchor = new_frag.map(String::from);
                            if !jump {
                                navigate_frame(cpu, slot, &dest_key, &resolved);
                            }
                            if let Some(b) = browser(cpu, slot) {
                                // A new page starts at its top, and so does
                                // a jump to `#`.
                                if !jump || anchor.is_none() {
                                    b.scroll_x = 0;
                                    b.scroll_y = 0;
                                }
                                b.pending_anchor = anchor;
                            }
                            ensure_layout(cpu, slot, hwnd);
                            return task::start(
                                cpu,
                                task::SHDOCVW,
                                vec![K_SCROLL_UPDATE, slot as u32, hwnd, 1, 1],
                                128,
                            );
                        }
                    }
                    return navigate_to_inner(cpu, slot, &resolved, true, true, None);
                }
                // Focus the browser child window before navigating so the
                // mouse wheel and arrow keys scroll the new page immediately.
                return navigate_to_inner(cpu, slot, &href, true, true, None);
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
            // If Navigate loaded a `<meta http-equiv="refresh">` page before
            // the window existed, start its timer now.
            if let Some(ms) = browser(cpu, slot)
                .filter(|b| b.refresh_url.is_some() && b.refresh_delay_ms > 0)
                .map(|b| b.refresh_delay_ms)
            {
                user32::message::set_timer(cpu, &[hwnd, REFRESH_TIMER_ID, ms, 0]);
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
                // from the persisted HTML/resource bytes (no disk I/O).
                let need_rebuild =
                    browser(cpu, slot).is_some_and(|b| b.doc.is_none() && b.saved_html.is_some());
                if need_rebuild {
                    rebuild_from_saved(cpu, slot);
                }
                let (vw, vh) = client_size(cpu, hwnd);
                // Temporarily take caches so we can pass `&mut Cpu` cleanly.
                let taken = browser(cpu, slot).map(|b| {
                    let needs_layout = b.layout.is_none() || b.layout_width != vw;
                    (
                        std::mem::take(&mut b.doc),
                        std::mem::take(&mut b.frame_docs),
                        std::mem::take(&mut b.images),
                        std::mem::take(&mut b.fonts),
                        std::mem::take(&mut b.layout),
                        b.pending_anchor.take(),
                        needs_layout,
                        b.scroll_x,
                        b.scroll_y,
                    )
                });
                if let Some((
                    Some(doc),
                    frame_docs,
                    images,
                    mut fonts,
                    mut layout,
                    pending_anchor,
                    needs_layout,
                    mut sx,
                    mut sy,
                )) = taken
                {
                    if needs_layout {
                        layout = Some(layout_browser_doc(
                            cpu,
                            hdc,
                            &doc,
                            &frame_docs,
                            &images,
                            &mut fonts,
                            vw,
                            vh,
                        ));
                    }
                    if let Some(ref l) = layout {
                        if let Some(ref anchor) = pending_anchor
                            && let Some(ay) = l.anchor_y(anchor)
                        {
                            sy = ay;
                        }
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
                        b.frame_docs = frame_docs;
                        b.images = images;
                        b.fonts = fonts;
                        b.owned_fonts = owned;
                        b.layout = layout;
                        b.layout_width = vw;
                        b.scroll_x = sx;
                        b.scroll_y = sy;
                    }
                } else if let Some((_, frame_docs, images, fonts, layout, _, _, _, _)) = taken {
                    // Empty browser: fill white.
                    if let Some(brush) = gdi32::create_solid_brush(cpu, &[html::rgb(255, 255, 255)])
                    {
                        user32::paint::fill(cpu, hdc, Rect::sized(0, 0, vw, vh), brush);
                        gdi32::delete_object(cpu, &[brush]);
                    }
                    if let Some(b) = browser(cpu, slot) {
                        b.frame_docs = frame_docs;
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
    if t.vars.get(4).copied().unwrap_or(0) != 0 && hwnd != 0 {
        t.set(4, 0);
        return Next::call(user32_fn(cpu, "SetFocus"), &[hwnd], t.step);
    }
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
    let v2_count = t.var(5) as usize;
    // Free the BSTR allocated for the previous Invoke call.
    let prev_bstr = t.var(4);
    if prev_bstr != 0 {
        oleaut32::free_bstr(cpu, prev_bstr);
        t.set(4, 0);
    }

    // Focus first if requested (e.g. clicking a link in WM_LBUTTONDOWN).
    if t.var(7) != 0 && hwnd != 0 {
        t.set(7, 0);
        return Next::call(user32_fn(cpu, "SetFocus"), &[hwnd], t.step);
    }

    let total_sinks = t.vars.len().saturating_sub(8);
    let v1_count = total_sinks.saturating_sub(v2_count);

    // Stage 0: BeforeNavigate2 (V2) / BeforeNavigate (V1), honouring Cancel.
    if t.var(6) == 0 {
        if t.step == 1 {
            let cancel = cpu.bus.guest_read_16(t.scratch + S_BUF + 200);
            if cancel != 0 {
                return Next::Done(S_OK);
            }
        }
        loop {
            let idx = t.var(3) as usize;
            if idx >= total_sinks {
                // Not cancelled: perform the navigation and switch to stage 1.
                finish_navigate(cpu, slot);
                t.set(6, 1);
                t.set(3, 0);
                break;
            }
            t.set(3, (idx + 1) as u32);
            let sink = t.var(8 + idx);
            let is_v2 = idx < v2_count;
            let still_advised = browser(cpu, slot).is_some_and(|b| {
                if is_v2 {
                    b.sinks_events2.contains(&sink)
                } else {
                    b.sinks_events.contains(&sink)
                }
            });
            if !still_advised {
                continue;
            }
            let Some(invoke) = ole32::method(cpu, sink, 6) else {
                continue;
            };
            let url = browser(cpu, slot)
                .map(|b| b.pending_nav_url.clone())
                .unwrap_or_default();
            let bstr = alloc_bstr(cpu, &url);
            t.set(4, bstr);
            let base = t.scratch + S_BUF;
            cpu.bus.guest_fill(base, 224, 0);
            let cancel_ptr = base + 200;
            let dp_at = base + 160;
            let iid_null = base + 176;
            if is_v2 {
                let Some(wb_disp) = iface_for(cpu, slot, V_WEBBROWSER2) else {
                    return Next::Done(S_OK);
                };
                // url_var at base+112, empty_var at base+128, flags_var at
                // base+144. Windows 98 SE passes Flags as VT_I4 0
                // (fixtures/probe-webbrowser/results-win98se-86box.txt).
                let url_var = base + 112;
                let empty_var = base + 128;
                let flags_var = base + 144;
                cpu.bus.guest_write_16(url_var, VT_BSTR);
                cpu.bus.guest_write_32(url_var + 8, bstr);
                cpu.bus.guest_write_16(empty_var, VT_EMPTY);
                cpu.bus.guest_write_16(flags_var, VT_I4);
                // 7 args in reverse order:
                // [0]=Cancel, [1]=Headers, [2]=PostData, [3]=TargetFrameName,
                // [4]=Flags, [5]=URL, [6]=pDisp.
                cpu.bus.guest_write_16(base, VT_BYREF | VT_BOOL);
                cpu.bus.guest_write_32(base + 8, cancel_ptr);
                for slot_i in 1..=4u32 {
                    let value = if slot_i == 4 { flags_var } else { empty_var };
                    cpu.bus
                        .guest_write_16(base + slot_i * 16, VT_BYREF | VT_VARIANT);
                    cpu.bus.guest_write_32(base + slot_i * 16 + 8, value);
                }
                cpu.bus.guest_write_16(base + 5 * 16, VT_BYREF | VT_VARIANT);
                cpu.bus.guest_write_32(base + 5 * 16 + 8, url_var);
                cpu.bus.guest_write_16(base + 6 * 16, VT_DISPATCH);
                cpu.bus.guest_write_32(base + 6 * 16 + 8, wb_disp);
                cpu.bus.guest_write_32(dp_at, base);
                cpu.bus.guest_write_32(dp_at + 8, 7);
                return Next::call(
                    invoke,
                    &[sink, 250, iid_null, 0, DISPATCH_METHOD, dp_at, 0, 0, 0],
                    1,
                );
            } else {
                // V1 BeforeNavigate (100): 6 args in reverse order:
                // [0]=Cancel, [1]=Headers(BSTR), [2]=PostData(VARIANT*),
                // [3]=TargetFrameName(BSTR), [4]=Flags(I4), [5]=URL(BSTR).
                let empty_var = base + 128;
                cpu.bus.guest_write_16(empty_var, VT_EMPTY);
                cpu.bus.guest_write_16(base, VT_BYREF | VT_BOOL);
                cpu.bus.guest_write_32(base + 8, cancel_ptr);
                cpu.bus.guest_write_16(base + 16, VT_BSTR);
                cpu.bus.guest_write_16(base + 32, VT_BYREF | VT_VARIANT);
                cpu.bus.guest_write_32(base + 32 + 8, empty_var);
                cpu.bus.guest_write_16(base + 48, VT_BSTR);
                cpu.bus.guest_write_16(base + 64, VT_I4);
                cpu.bus.guest_write_16(base + 80, VT_BSTR);
                cpu.bus.guest_write_32(base + 80 + 8, bstr);
                cpu.bus.guest_write_32(dp_at, base);
                cpu.bus.guest_write_32(dp_at + 8, 6);
                return Next::call(
                    invoke,
                    &[sink, 100, iid_null, 0, DISPATCH_METHOD, dp_at, 0, 0, 0],
                    1,
                );
            }
        }
    }

    // Stage 1: invalidate window once, then fire post-navigation events.
    if t.step < 2 && hwnd != 0 {
        return Next::call(user32_fn(cpu, "InvalidateRect"), &[hwnd, 0, 1], 2);
    }

    // 7 events per V2 sink, 6 events per V1 sink.
    let v2_total_phases = v2_count * 7;
    let total_phases = v2_total_phases + v1_count * 6;
    loop {
        let phase = t.var(3) as usize;
        if total_sinks == 0 || phase >= total_phases {
            return Next::Done(S_OK);
        }
        t.set(3, (phase + 1) as u32);
        let (is_v2, sink_idx, sub) = if phase < v2_total_phases {
            (true, phase / 7, phase % 7)
        } else {
            let p = phase - v2_total_phases;
            (false, v2_count + p / 6, p % 6)
        };
        let sink = t.var(8 + sink_idx);
        let still_advised = browser(cpu, slot).is_some_and(|b| {
            if is_v2 {
                b.sinks_events2.contains(&sink)
            } else {
                b.sinks_events.contains(&sink)
            }
        });
        if !still_advised {
            continue;
        }
        let Some(invoke) = ole32::method(cpu, sink, 6) else {
            continue;
        };
        let cp = super::nls::ansi(cpu);
        let (url, title, can_back, can_fwd) = browser(cpu, slot)
            .map(|b| {
                let u = b.url.clone();
                let ti = if !b.title.is_empty() {
                    b.title.clone()
                } else {
                    format_location_url(&b.url, cp)
                };
                (
                    u,
                    ti,
                    b.history_pos > 0,
                    b.history_pos + 1 < b.history.len(),
                )
            })
            .unwrap_or_default();
        let args_at = t.scratch + S_BUF;
        let url_var = args_at + 32;
        let dp_at = args_at + 48;
        let iid_null = args_at + 64;
        cpu.bus.guest_fill(args_at, 80, 0);

        match sub {
            // DownloadBegin (106): 0 args
            0 => {
                cpu.bus.guest_write_32(dp_at, args_at);
                cpu.bus.guest_write_32(dp_at + 8, 0);
                return Next::call(
                    invoke,
                    &[sink, 106, iid_null, 0, DISPATCH_METHOD, dp_at, 0, 0, 0],
                    2,
                );
            }
            // CommandStateChange (105): CSC_NAVIGATEBACK (2) / CSC_NAVIGATEFORWARD (1)
            1 | 2 => {
                let (cmd, enabled) = if sub == 1 {
                    (2u32, can_back)
                } else {
                    (1u32, can_fwd)
                };
                // Reverse order: [0]=Enable (VT_BOOL), [1]=Command (VT_I4)
                cpu.bus.guest_write_16(args_at, VT_BOOL);
                cpu.bus.guest_write_16(
                    args_at + 8,
                    if enabled { VARIANT_TRUE } else { VARIANT_FALSE },
                );
                cpu.bus.guest_write_16(args_at + 16, VT_I4);
                cpu.bus.guest_write_32(args_at + 24, cmd);
                cpu.bus.guest_write_32(dp_at, args_at);
                cpu.bus.guest_write_32(dp_at + 8, 2);
                return Next::call(
                    invoke,
                    &[sink, 105, iid_null, 0, DISPATCH_METHOD, dp_at, 0, 0, 0],
                    2,
                );
            }
            // NavigateComplete2 (252) for V2, or NavigateComplete (101) for V1.
            3 => {
                let bstr = alloc_bstr(cpu, &url);
                t.set(4, bstr);
                if is_v2 {
                    let Some(wb_disp) = iface_for(cpu, slot, V_WEBBROWSER2) else {
                        return Next::Done(S_OK);
                    };
                    cpu.bus.guest_write_16(url_var, VT_BSTR);
                    cpu.bus.guest_write_32(url_var + 8, bstr);
                    cpu.bus.guest_write_16(args_at, VT_BYREF | VT_VARIANT);
                    cpu.bus.guest_write_32(args_at + 8, url_var);
                    cpu.bus.guest_write_16(args_at + 16, VT_DISPATCH);
                    cpu.bus.guest_write_32(args_at + 24, wb_disp);
                    cpu.bus.guest_write_32(dp_at, args_at);
                    cpu.bus.guest_write_32(dp_at + 8, 2);
                    return Next::call(
                        invoke,
                        &[sink, 252, iid_null, 0, DISPATCH_METHOD, dp_at, 0, 0, 0],
                        2,
                    );
                } else {
                    cpu.bus.guest_write_16(args_at, VT_BSTR);
                    cpu.bus.guest_write_32(args_at + 8, bstr);
                    cpu.bus.guest_write_32(dp_at, args_at);
                    cpu.bus.guest_write_32(dp_at + 8, 1);
                    return Next::call(
                        invoke,
                        &[sink, 101, iid_null, 0, DISPATCH_METHOD, dp_at, 0, 0, 0],
                        2,
                    );
                }
            }
            // DownloadComplete (104): 0 args
            4 => {
                cpu.bus.guest_write_32(dp_at, args_at);
                cpu.bus.guest_write_32(dp_at + 8, 0);
                return Next::call(
                    invoke,
                    &[sink, 104, iid_null, 0, DISPATCH_METHOD, dp_at, 0, 0, 0],
                    2,
                );
            }
            // TitleChange (113): 1 arg: Text (VT_BSTR)
            5 => {
                let bstr = alloc_bstr(cpu, &title);
                t.set(4, bstr);
                cpu.bus.guest_write_16(args_at, VT_BSTR);
                cpu.bus.guest_write_32(args_at + 8, bstr);
                cpu.bus.guest_write_32(dp_at, args_at);
                cpu.bus.guest_write_32(dp_at + 8, 1);
                return Next::call(
                    invoke,
                    &[sink, 113, iid_null, 0, DISPATCH_METHOD, dp_at, 0, 0, 0],
                    2,
                );
            }
            // DocumentComplete (259) for V2 only.
            6 => {
                let bstr = alloc_bstr(cpu, &url);
                t.set(4, bstr);
                let Some(wb_disp) = iface_for(cpu, slot, V_WEBBROWSER2) else {
                    return Next::Done(S_OK);
                };
                cpu.bus.guest_write_16(url_var, VT_BSTR);
                cpu.bus.guest_write_32(url_var + 8, bstr);
                cpu.bus.guest_write_16(args_at, VT_BYREF | VT_VARIANT);
                cpu.bus.guest_write_32(args_at + 8, url_var);
                cpu.bus.guest_write_16(args_at + 16, VT_DISPATCH);
                cpu.bus.guest_write_32(args_at + 24, wb_disp);
                cpu.bus.guest_write_32(dp_at, args_at);
                cpu.bus.guest_write_32(dp_at + 8, 2);
                return Next::call(
                    invoke,
                    &[sink, 259, iid_null, 0, DISPATCH_METHOD, dp_at, 0, 0, 0],
                    2,
                );
            }
            _ => unreachable!(),
        }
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
        use crate::win32::nls::CodePage;
        assert_eq!(
            resolve_url(
                "C:\\Games\\Links\\links1.html",
                "links2.html",
                CodePage::WESTERN
            ),
            "C:\\Games\\Links\\links2.html"
        );
        assert_eq!(
            resolve_local_path(
                "C:\\Games\\Links",
                "../Grusskarten/online/pfeil1.gif",
                CodePage::WESTERN
            ),
            "C:\\Games\\Grusskarten\\online\\pfeil1.gif"
        );
        assert_eq!(
            resolve_url(
                "file:///C:/Games/Lexikon/start.htm",
                "aragorn.htm#top",
                CodePage::WESTERN
            ),
            "C:\\Games\\Lexikon\\aragorn.htm#top"
        );
        assert_eq!(
            resolve_url(
                "C:\\Games\\Lexikon\\start.htm",
                "#kapitel3",
                CodePage::WESTERN
            ),
            "C:\\Games\\Lexikon\\start.htm#kapitel3"
        );
        assert_eq!(
            resolve_local_path(
                "C:\\Game\\html",
                "file:///C:/Game/pics/a.gif",
                CodePage::WESTERN
            ),
            "C:\\Game\\pics\\a.gif"
        );
        // Non-ASCII names with multi-byte UTF-8 across byte index 5 must not panic.
        assert_eq!(
            resolve_local_path("C:\\Game", "Straße.gif", CodePage::WESTERN),
            "C:\\Game\\Straße.gif"
        );
        assert_eq!(
            resolve_url(
                "C:\\Game\\start.htm",
                "Burgübersicht.htm",
                CodePage::WESTERN
            ),
            "C:\\Game\\Burgübersicht.htm"
        );
        assert_eq!(
            format_location_url("C:\\Games\\My Dir\\start.htm#sec1", CodePage::WESTERN),
            "file:///C:/Games/My%20Dir/start.htm#sec1"
        );
        assert_eq!(
            format_location_url("C:\\WBPROBE\\Straße.htm", CodePage::WESTERN),
            "file:///C:/WBPROBE/Stra%DFe.htm"
        );
        assert_eq!(
            url_to_win_path(
                "file://localhost/C:/Games/Lexikon/start.htm?v=1#top",
                CodePage::WESTERN
            ),
            "C:\\Games\\Lexikon\\start.htm"
        );
        assert_eq!(
            resolve_local_path("C:\\Games\\Links", "/img/a.gif?cache=1", CodePage::WESTERN),
            "C:\\img\\a.gif"
        );
        // Non-ASCII UTF-8 bytes at byte index 10 must not panic.
        assert_eq!(
            url_to_win_path("file:///C:/Grußkarten/index.htm", CodePage::WESTERN),
            "C:\\Grußkarten\\index.htm"
        );
    }

    #[test]
    fn location_url_reads_back_in_the_system_code_page() {
        use crate::win32::nls::CodePage;
        // The host navigates to the address that get_LocationURL gave it.
        for (cp, path) in [
            (1252, "C:\\Spiele\\Stra\u{df}e.htm"),
            (1251, "C:\\\u{418}\u{433}\u{440}\u{430}\\100% a.htm"),
            (1250, "C:\\\u{141}\u{f3}d\u{17a}\\a.htm"),
            (932, "C:\\\u{8868}\u{30bd}\\a.htm"),
        ] {
            let cp = CodePage::by_number(cp).unwrap();
            assert_eq!(url_to_win_path(&format_location_url(path, cp), cp), path);
        }
        // UTF-8 escapes are read too, beside a letter that isn't escaped.
        assert_eq!(
            url_to_win_path("file:///C:/\u{e4}/Gru%C3%9F%DF%zz%.htm", CodePage::WESTERN),
            "C:\\\u{e4}\\Gru\u{c3}\u{178}\u{df}%zz%.htm"
        );
        assert_eq!(
            url_to_win_path("file:///C:/Gru%C3%9F.htm", CodePage::WESTERN),
            "C:\\Gru\u{df}.htm"
        );
    }

    #[test]
    fn frames_without_a_page_are_still_listed() {
        // A link finds its target by these keys; without one it would
        // replace the whole frameset.
        let doc = html::parse(
            "<frameset cols=100,*><frame src=menu.htm name=Menu>\
             <frameset rows=*,*><frame name=main><frame src=about:blank name=low>\
             </frameset></frameset>",
            |_| None,
        );
        let fs = render::find_frameset(&doc.nodes).unwrap();
        let mut found = Vec::new();
        collect_frame_srcs(&fs.children, &mut found);
        let found: Vec<_> = found
            .iter()
            .map(|(k, u)| (k.as_str(), u.as_str()))
            .collect();
        assert_eq!(
            found,
            [("menu", "menu.htm"), ("main", ""), ("low", "about:blank")]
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

    #[test]
    fn html_caps_nesting_and_handles_trailing_slash_refresh_and_charset() {
        // 1000 unclosed <dt>/<dd> entries must not overflow the host stack.
        let mut glossary = String::from("<dl>");
        for i in 0..1000 {
            glossary.push_str(&format!("<dt>Term {i}<dd>Text {i}"));
        }
        glossary.push_str("</dl>");
        let doc = html::parse(&glossary, |_| None);
        assert!(!doc.nodes.is_empty());

        // Unquoted href ending in `/` must stay clickable and keep its `/`.
        let link_doc = html::parse("<a href=http://www.foo.com/>Foo</a>", |_| None);
        let a = link_doc.nodes.iter().find_map(|n| match n {
            html::Node::Element(e) if e.tag == "a" => Some(e),
            _ => None,
        });
        let a = a.expect("anchor element");
        assert_eq!(a.attr("href"), Some("http://www.foo.com/"));
        assert!(!a.children.is_empty());

        // `<meta http-equiv="refresh">` is recorded on Document.
        let ref_doc = html::parse(
            "<html><head><meta http-equiv=refresh content=\"5;URL=main.htm\"></head></html>",
            |_| None,
        );
        assert_eq!(ref_doc.refresh, Some((5, "main.htm".to_string())));

        // `<meta charset="windows-1251">` decodes Cyrillic bytes and picks RUSSIAN_CHARSET.
        let mut cyr = b"<meta charset=\"windows-1251\">".to_vec();
        cyr.extend_from_slice(&[0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2]); // "Привет" in CP1251
        let (decoded, cp, charset) =
            html::decode_bytes_cp(&cyr, super::super::nls::CodePage::WESTERN);
        assert!(decoded.contains("Привет"));
        assert_eq!(cp, 1251);
        assert_eq!(charset, super::super::nls::RUSSIAN_CHARSET);
    }

    #[test]
    fn script_scoping_chains_references_syntax_and_builtins() {
        // Lexical scoping: inner global `i` must not clobber outer local `var i`.
        let mut eng = script::Engine::new();
        let out = eng.eval(
            "function inner(){ for (i=0;i<2;i++) {} }\
             function outer(){ var i; for (i=0;i<4;i++) { document.write(i); inner(); } }\
             outer();",
        );
        assert_eq!(out, "0123");

        // Long `+` chain (>64 operators) must not lose its prefix or produce NaN.
        let mut chain = String::from("document.write('FIRST'");
        for i in 0..80 {
            chain.push_str(&format!("+'{i}'"));
        }
        chain.push_str(");");
        let mut eng2 = script::Engine::new();
        let out2 = eng2.eval(&chain);
        assert!(out2.starts_with("FIRST0123"));
        assert!(!out2.contains("NaN"));

        // Array reference semantics + iterative drop safety for all nesting forms.
        let mut eng3 = script::Engine::new();
        let out3 = eng3.eval(
            "function f(a){ a[0]='set'; }\
             var t=new Array(2); f(t); document.write(t[0]);\
             function deep1(){ var c=[1]; for (var k=0; k<20000; k++) { c=[c]; } }\
             function deep2(){ var c=[1]; for (var k=0; k<20000; k++) { var b=[0]; b[0]=c; c=b; } }\
             function deep3(){ var c=[1]; for (var k=0; k<20000; k++) { var b=new Array(); b.push(c); c=b; } }\
             deep1(); deep2(); deep3();",
        );
        assert_eq!(out3, "set");

        // Ternary, strict switch, do..while, try/throw/catch, typeof, function expr,
        // comma for-update, string comparison, unescape UTF-8 safety, builtins.
        let mut eng4 = script::Engine::new();
        let out4 = eng4.eval(
            "var n=2;\
             document.write(n==2 ? 'x' : 'y');\
             switch('1'){ case 1: document.write('BAD'); break; case '1': document.write('S'); break; }\
             var d=0; do { d++; } while (d<3); document.write(d);\
             try { throw 'err'; document.write('BAD'); } catch(e) { document.write(e); }\
             window.onload = function(){ document.write('BAD'); };\
             if (parseInt(navigator.appVersion) >= 4 && document.all) document.write('IE');\
             if ('b' > 'a' && '10' < '9') document.write('CMP');\
             for (var i=0, j=2; i<2; i++, j--) document.write(i + ':' + j + ',');\
             document.write(unescape('%aä%u00DF'));\
             document.write('aragorn.htm'.substring(0,7));\
             document.write(typeof n);",
        );
        assert_eq!(out4, "xS3errIECMP0:2,1:1,%aäßaragornnumber");

        // Unsupported syntax (object literal, for-in) aborts cleanly instead of running wrongly.
        let mut eng5 = script::Engine::new();
        assert_eq!(eng5.eval("var o={a:1}; document.write(o.a);"), "");
        assert!(!eng5.warnings.is_empty());
        let mut eng6 = script::Engine::new();
        assert_eq!(eng6.eval("for (var k in t) document.write(k);"), "");
        assert!(!eng6.warnings.is_empty());
    }

    #[test]
    fn dispid_lookup_maps_iwebbrowser2_members() {
        assert_eq!(wb_dispid_by_name("Name"), Some(0));
        assert_eq!(wb_dispid_by_name("FullName"), Some(400));
        assert_eq!(wb_dispid_by_name("Path"), Some(401));
        assert_eq!(wb_dispid_by_name("StatusText"), Some(404));
        assert_eq!(wb_dispid_by_name("Navigate"), Some(104));
        assert_eq!(wb_dispid_by_name("Navigate2"), Some(500));
        assert_eq!(wb_dispid_by_name("GoBack"), Some(100));
        assert_eq!(wb_dispid_by_name("Refresh"), Some(-550));
        assert_eq!(wb_dispid_by_name("Refresh2"), Some(105));
        assert_eq!(wb_dispid_by_name("Stop"), Some(106));
        assert_eq!(wb_dispid_by_name("LocationURL"), Some(211));
        assert_eq!(wb_dispid_by_name("ReadyState"), Some(-525));
        assert_eq!(wb_dispid_by_name("ExecWB"), Some(502));
        assert_eq!(wb_dispid_by_name("NoSuchMember"), None);
    }

    /// The values that fixtures/probe-webbrowser/jscript-dates.js gets from
    /// the real JScript.
    #[test]
    fn script_dates_match_jscript() {
        for (code, value) in [
            ("new Date(1899, 5, 1).getYear()", "1899"),
            ("new Date(1900, 5, 1).getYear()", "0"),
            ("new Date(1998, 5, 1).getYear()", "98"),
            ("new Date(1999, 11, 31).getYear()", "99"),
            ("new Date(2001, 5, 1).getYear()", "2001"),
            ("new Date(98, 0, 1).getFullYear()", "1998"),
            ("new Date(2001, 2, 0).getDate()", "28"),
            ("new Date('December 24, 2001 18:30:00').getHours()", "18"),
            ("new Date('24 Dec 2001').getDate()", "24"),
            ("new Date('12/24/2001 6:30 PM').getHours()", "18"),
            ("new Date('12/24/98').getFullYear()", "1998"),
            ("new Date('12-24-2001').getDate()", "24"),
            ("new Date('2001/12/24').getDate()", "24"),
            ("new Date('2001-12-24').getDate()", "NaN"),
            ("new Date('bad').getDate()", "NaN"),
        ] {
            let mut engine = script::Engine::new();
            let out = engine.eval(&format!("document.write({code});"));
            assert_eq!(out, value, "{code}");
        }
    }

    #[test]
    fn script_decodes_hex_escapes() {
        let mut engine = script::Engine::new();
        let out = engine.eval(r"document.write('Gr\u00fcn \xDF \xg');");
        assert_eq!(out, "Gr\u{fc}n \u{df} xg");
    }

    #[test]
    fn script_throw_ends_the_statement_that_called() {
        let mut engine = script::Engine::new();
        let out = engine.eval(
            "var n = 1, s = 'a';\
             function fail() { document.write('1'); throw 'bad'; }\
             function call() { document.write('0' + fail()); document.write('no'); }\
             try { n += call(); document.write('no'); } catch (e) { document.write(e + n); }\
             n += 2, s += 'b';\
             document.write((0, n) + s);",
        );
        assert_eq!(out, "1bad13ab");
    }

    #[test]
    fn script_refuses_a_member_chain_too_long_to_drop() {
        // Each link is a box in the one before: this many overflowed the
        // host stack when the tree was dropped.
        let mut engine = script::Engine::new();
        let chain = format!("var a = b{};", ".c".repeat(200_000));
        assert_eq!(engine.eval(&chain), "");
        assert!(!engine.warnings.is_empty());
    }

    #[test]
    fn script_arrays_and_joins_count_against_the_step_limit() {
        // Without a limit this loop takes gigabytes of memory.
        let mut engine = script::Engine::new();
        let out = engine.eval(
            "var a = [], n = 0;\
             for (var i = 0; i < 16384; i++) { a[i] = new Array(16384); n = i; }\
             document.write('no');",
        );
        assert_eq!(out, "");
        // A separator counts towards a string's longest length.
        let mut engine = script::Engine::new();
        let out = engine.eval(
            "var s = 'x'; for (var i = 0; i < 19; i++) { s += s; }\
             document.write(new Array(16384).join(s).length);",
        );
        assert_eq!(out, "1048576");
    }

    #[test]
    fn frame_sizes_fill_the_window() {
        for (spec, total, sizes) in [
            ("150,*", 640, vec![150, 490]),
            ("*,*,*", 640, vec![213, 213, 214]),
            ("20%,80%", 640, vec![128, 512]),
            ("100,300", 800, vec![200, 600]),
            ("300,300,*", 400, vec![200, 200, 1]),
        ] {
            assert_eq!(render::parse_frame_sizes(spec, total), sizes, "{spec}");
        }
    }

    #[test]
    fn a_frameset_with_rows_and_columns_is_a_grid() {
        let places = |attrs: &str| {
            let doc = html::parse(&format!("<frameset {attrs}></frameset>"), |_| None);
            let fs = render::find_frameset(&doc.nodes).unwrap();
            frame_rects(fs, Rect::sized(0, 0, 640, 480))
                .map(|r| (r.left, r.top, r.width(), r.height()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            places("rows=80,* cols=*"),
            [(0, 0, 640, 80), (0, 80, 640, 400)]
        );
        assert_eq!(
            places("rows=*,* cols=100,*"),
            [
                (0, 0, 100, 240),
                (100, 0, 540, 240),
                (0, 240, 100, 240),
                (100, 240, 540, 240)
            ]
        );
    }

    #[test]
    fn iso_8859_2_letters_are_not_read_as_windows_1250() {
        let mut page = b"<meta charset=iso-8859-2>".to_vec();
        page.extend_from_slice(&[0xB1, 0xB6, 0xB9, 0xA9, 0xE9]);
        let (text, cp, _) = html::decode_bytes_cp(&page, crate::win32::nls::CodePage::WESTERN);
        assert!(
            text.ends_with(">\u{105}\u{15b}\u{161}\u{160}\u{e9}"),
            "{text}"
        );
        assert_eq!(cp, 1250);
    }

    #[test]
    fn script_reads_numbers_with_a_point_first_or_an_exponent() {
        let mut engine = script::Engine::new();
        let out = engine.eval("document.write(.5 + 1.5 + ' ' + 1e3 + ' ' + 2.5E-1 + ' ' + 5.);");
        assert_eq!(out, "2 1000 0.25 5");
    }

    #[test]
    fn script_runs_constructors_and_names_array_entries() {
        let mut engine = script::Engine::new();
        let out = engine.eval(
            "function Link(name, url) { this.name = name; this.url = url; this.show = show; }\
             function show() { document.write('[' + this.name + ' ' + this.url + ']'); }\
             var links = new Array(new Link('A', 'a.htm'), new Link('B', 'b.htm'));\
             for (var i = 0; i < links.length; i++) links[i].show();\
             var by = new Array(); by['home'] = 'h'; by.next = 'n'; by['1'] = 'x';\
             document.write(by.home + by['next'] + by[1] + by.length);",
        );
        assert_eq!(out, "[A a.htm][B b.htm]hnx2");
    }

    #[test]
    fn script_dates_take_their_arguments() {
        let mut engine = script::Engine::new();
        let out = engine.eval(
            "var a = new Date(2001, 11, 24), b = new Date('December 25, 2001 06:00 PM');\
             document.write((b - a) / 3600000 + ' ' + a.getDay() + ' ' + b.getHours());\
             var c = new Date(99, 12, 1), d = new Date(1999, 0, 1), e = new Date('x');\
             document.write(' ' + c.getYear() + ' ' + d.getYear() + ' ' + e.getTime());",
        );
        assert_eq!(out, "42 1 18 2000 99 NaN");
    }

    #[test]
    fn a_page_names_its_pictures_by_path() {
        use crate::win32::nls::CodePage;
        let mut doc = parse_page(
            b"<base target=Main><body background=bg.gif><img src=../pics/a.gif></body>",
            "C:\\Game\\menu",
            CodePage::WESTERN,
            script::Clock::default(),
            |_| None,
        );
        let mut paths = Vec::new();
        visit_image_refs(&mut doc, &mut |path: &mut String| paths.push(path.clone()));
        assert_eq!(paths, ["C:\\Game\\menu\\bg.gif", "C:\\Game\\pics\\a.gif"]);
        assert_eq!(doc.base_target, "Main");
    }

    #[test]
    fn a_frameset_in_a_frame_has_its_own_frames() {
        use crate::win32::nls::CodePage;
        let page = |source: &str| html::parse(source, |_| None);
        let outer = page(
            "<frameset cols=*,*><frame src=menu.htm name=menu>\
             <frame src=in/set.htm name=main></frameset>",
        );
        let frames = frames_of(&outer, "C:\\Game\\index.htm", CodePage::WESTERN);
        let frames: Vec<_> = frames
            .iter()
            .map(|(k, u)| (k.as_str(), u.as_str()))
            .collect();
        assert_eq!(
            frames,
            [
                ("menu", "C:\\Game\\menu.htm"),
                ("main", "C:\\Game\\in\\set.htm")
            ]
        );
        // `old` is left from a page that `main` showed before.
        let docs = HashMap::from([
            ("menu".to_string(), page("Menu")),
            (
                "main".to_string(),
                page("<frameset rows=*><frame src=low.htm name=low></frameset>"),
            ),
            ("low".to_string(), page("Low")),
            ("old".to_string(), page("Old")),
        ]);
        let shown = frames_shown(&outer, &docs);
        let want = ["menu", "main", "low"].map(String::from);
        assert_eq!(shown, HashSet::from(want));
    }

    #[test]
    fn a_jump_within_a_page_is_an_entry_of_the_history() {
        use crate::win32::nls::CodePage;
        // `#` goes to the top of the page: without it the page reloads.
        assert_eq!(
            resolve_url("C:\\a.htm#x", "#", CodePage::WESTERN),
            "C:\\a.htm#"
        );
        let mut b = WebBrowser::default();
        for url in ["C:\\p.htm", "C:\\a.htm", "C:\\a.htm#x"] {
            b.url = url.to_string();
            record_history(&mut b, true, None);
        }
        assert_eq!((b.history.len(), b.history_pos), (3, 2));
        record_history(&mut b, false, Some(1));
        assert_eq!(b.history_pos, 1);
        // A new page takes the place of what GoForward would go to.
        b.url = "C:\\b.htm".to_string();
        record_history(&mut b, true, None);
        assert_eq!(b.history, ["C:\\p.htm", "C:\\a.htm", "C:\\b.htm"]);
        assert_eq!(b.history_pos, 2);
    }
}
