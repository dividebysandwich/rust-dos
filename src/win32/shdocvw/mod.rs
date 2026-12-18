//! SHDOCVW.DLL: the built-in Microsoft WebBrowser ActiveX control
//! (`CLSID_WebBrowser`, `{8856F961-340A-11D0-A96B-00C04FD705A2}`).
//!
//! Hosts local HTML pages (with JPEG/GIF/PNG images, tables, floating
//! sidebars, and synchronous `document.write` `<script>` blocks) inside a
//! Win32 child window embedded via `IOleObject` / `IOleInPlaceObject`.
//! Used by Delphi (`TWebBrowser`), VB, and MFC apps such as Das Geheimnis
//! der Ringe's Lexikon, Links and Grußkarten modules.

mod events;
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
pub(super) const SAVED: u16 = 202;

/// The W32 save-state version that first saves the values PutProperty
/// stored (`WebBrowser::properties`).
pub(super) const PROPERTIES_SAVED: u16 = 206;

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
/// The IDispatch of a frame, which the events of a frame's page carry.
const V_FRAME: usize = 12;
/// IEnumConnectionPoints.
const V_ENUMCP: usize = 13;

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
const DISP_E_PARAMNOTFOUND: u32 = 0x8002_0004;
const DISP_E_EXCEPTION: u32 = 0x8002_0009;
const DISPID_PROPERTYPUT: i32 = -3;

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
const K_ADVISE: u32 = 8;
const K_EVENTS: u32 = 9;
const K_ONESHOT: u32 = 10;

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
    /// An address was looked up online, after the status text of the
    /// check for a proxy (`fail-win98se-86box.txt`, 8a).
    proxy_detected: bool,
    /// The last number given to a control or to a list of its steps
    /// (`WebBrowser::serial`, `WebBrowser::event_gen`).
    last_serial: u32,
}

crate::state_fields!(State {
    browsers,
    class_registered,
    proxy_detected,
    last_serial
});

impl State {
    /// A number that no control or list of steps of the process has had.
    fn next_serial(&mut self) -> u32 {
        self.last_serial = self.last_serial.wrapping_add(1).max(1);
        self.last_serial
    }

    /// Give the control in `slot` a new number for its list of steps,
    /// which no list of the process has had: a task left from an earlier
    /// list, of this control or of one released in its place, stops.
    fn renumber(&mut self, slot: usize) {
        let serial = self.next_serial();
        if let Some(Some(b)) = self.browsers.get_mut(slot) {
            b.event_gen = serial;
        }
    }
}

/// One WebBrowser ActiveX control instance.
#[derive(Clone, Debug, Default)]
struct WebBrowser {
    /// The control's number, which no other control of the process has
    /// had: a task left from a released control doesn't drive the one
    /// made in its place.
    serial: u32,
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
    /// Busy, as a navigation sets it.
    busy: bool,
    /// The steps of the navigation under way that are still to come
    /// (`events`), and the number of the list, which each new navigation
    /// changes to one no list of the process has had.
    events: VecDeque<events::Ev>,
    event_gen: u32,
    /// The list that a task is sending, or 0.
    firing_gen: u32,
    /// Whether the control has started a navigation.
    navigated: bool,
    /// The program's post data for the navigation under way.
    pending_post: Option<Vec<u8>>,
    /// The post data of a navigation whose BeforeNavigate2 a sink
    /// cancelled, which the next navigation without post data of its own
    /// sends: Windows 98 SE does that (1n, then 6a, in
    /// `events-win98se-86box.txt`).
    kept_post: Option<Vec<u8>>,
    /// navNoHistory: the new address takes the place of the current one
    /// in the history.
    pending_nav_replace: bool,
    /// The objects that the events of frames carry, one for each frame
    /// by its key.
    frame_objs: Vec<(String, u32)>,
    /// The values that PutProperty stored, by name.
    properties: crate::savestate::Since<PROPERTIES_SAVED, Vec<Property>>,
    // Non-saved caches rebuilt lazily from saved_html/saved_resources.
    doc: Option<html::Document>,
    frame_docs: HashMap<String, html::Document>,
    layout: Option<render::Layout>,
    layout_width: i32,
    images: HashMap<String, render::DecodedImage>,
    fonts: HashMap<render::FontSpec, u32>,
    last_vscroll: Option<(i32, i32, i32)>,
    last_hscroll: Option<(i32, i32, i32)>,
    /// The page that the navigation under way read, until it shows it.
    pending_page: Option<Box<Page>>,
}

crate::state_fields!(WebBrowser {
    serial,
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
    refresh_delay_ms,
    busy,
    events,
    event_gen,
    firing_gen,
    navigated,
    pending_post,
    kept_post,
    pending_nav_replace,
    frame_objs,
    properties
} skip {
    doc,
    frame_docs,
    layout,
    layout_width,
    images,
    fonts,
    last_vscroll,
    last_hscroll,
    pending_page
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
    let serial = state(cpu).next_serial();
    let b = WebBrowser {
        serial,
        v1,
        refs: 1,
        visible: true,
        address_bar: true,
        menu_bar: true,
        status_bar: true,
        tool_bar: -1,
        resizable: true,
        register_as_drop_target: true,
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
    // Only DLLVERSIONINFO's own size (`props-win98se-86box.txt`, 11).
    if !writable(cpu, at, 20) || cpu.bus.guest_read_32(at) != 20 {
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
    let frames = b.frame_objs.iter().map(|(_, p)| p);
    for &p in b.cp_ifaces.iter().chain(frames) {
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

/// The members of IWebBrowser2, by name.
const MEMBERS: [&str; 46] = [
    "Name",
    "GoBack",
    "GoForward",
    "GoHome",
    "GoSearch",
    "Navigate",
    "Refresh",
    "Refresh2",
    "Stop",
    "Application",
    "Parent",
    "Container",
    "Document",
    "TopLevelContainer",
    "Type",
    "Left",
    "Top",
    "Width",
    "Height",
    "LocationName",
    "LocationURL",
    "Busy",
    "Quit",
    "ClientToWindow",
    "PutProperty",
    "GetProperty",
    "FullName",
    "Path",
    "Visible",
    "StatusBar",
    "StatusText",
    "ToolBar",
    "MenuBar",
    "FullScreen",
    "Navigate2",
    "QueryStatusWB",
    "ExecWB",
    "ShowBrowserBar",
    "Offline",
    "Silent",
    "RegisterAsBrowser",
    "RegisterAsDropTarget",
    "TheaterMode",
    "AddressBar",
    "Resizable",
    "HWND",
];

/// The name of the IWebBrowser2 member `dispid`, if it is one.
fn wb_dispid_by_name_of(dispid: i32) -> Option<&'static str> {
    std::iter::once("ReadyState")
        .chain(MEMBERS)
        .find(|n| wb_dispid_by_name(n) == Some(dispid))
}

/// The names of a member's parameters, as ExDisp.Idl gives them: a
/// property's put has the one of its value.
fn param_names(dispid: i32) -> &'static [&'static str] {
    match dispid {
        104 | 500 => &["URL", "Flags", "TargetFrameName", "PostData", "Headers"],
        105 => &["Level"],
        206 => &["Left"],
        207 => &["Top"],
        208 => &["Width"],
        209 => &["Height"],
        301 => &["pcx", "pcy"],
        302 => &["Property", "vtValue"],
        303 => &["Property"],
        402 | 403 | 405 | 406 | 555 | 556 => &["Value"],
        404 => &["StatusText"],
        407 => &["bFullScreen"],
        501 => &["cmdID"],
        502 => &["cmdID", "cmdexecopt", "pvaIn", "pvaOut"],
        503 => &["pvaClsid", "pvarShow", "pvarSize"],
        550 => &["bOffline"],
        551 => &["bSilent"],
        552..=554 => &["bRegister"],
        _ => &[],
    }
}

/// GetIDsOfNames: the member's dispid, then its parameters' places, -1
/// for each name that isn't one (`props-win98se-86box.txt`, 10).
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
    let mut member = None;
    for i in 0..c_names {
        let name_ptr = if cpu
            .bus
            .guest_probe(rgsz_names.wrapping_add(i * 4), 4, false)
        {
            cpu.bus.guest_read_32(rgsz_names.wrapping_add(i * 4))
        } else {
            0
        };
        let name = read_wide_z(cpu, name_ptr);
        let dispid = if i == 0 {
            member = wb_dispid_by_name(&name);
            member.map(|id| id as u32)
        } else {
            member.and_then(|m| {
                param_names(m)
                    .iter()
                    .position(|p| p.eq_ignore_ascii_case(&name))
                    .map(|at| at as u32)
            })
        };
        let dispid = dispid.unwrap_or(DISPID_UNKNOWN);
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

/// The argument of a method's parameter `param` (its place, as
/// GetIDsOfNames gives it) in the DISPPARAMS at `p_disp_params`: the one
/// named so, or the one at that place among those not named, which come
/// after the named ones in rgvarg, last first.
fn method_arg(cpu: &mut Cpu, p_disp_params: u32, param: u32) -> Option<u32> {
    if p_disp_params == 0 || !cpu.bus.guest_probe(p_disp_params, 16, false) {
        return None;
    }
    let rgvarg = cpu.bus.guest_read_32(p_disp_params);
    let named = cpu.bus.guest_read_32(p_disp_params + 4);
    let c_args = cpu.bus.guest_read_32(p_disp_params + 8).min(64);
    let c_named = cpu.bus.guest_read_32(p_disp_params + 12).min(c_args);
    if rgvarg == 0 {
        return None;
    }
    let names_readable = c_named == 0 || cpu.bus.guest_probe(named, 4 * c_named as usize, false);
    let mut index = None;
    if names_readable {
        index = (0..c_named).find(|&i| cpu.bus.guest_read_32(named + 4 * i) == param);
    }
    let index = index.or_else(|| {
        let positional = c_args - c_named;
        (param < positional).then(|| c_args - 1 - param)
    })?;
    let addr = rgvarg.wrapping_add(index * 16);
    cpu.bus.guest_probe(addr, 16, false).then_some(addr)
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

/// The members that can only be read: Invoke's put of one gives
/// DISP_E_BADPARAMCOUNT (`props-win98se-86box.txt`, 10: LocationURL).
const READ_ONLY: [i32; 14] = [
    0, 200, 201, 202, 203, 204, 205, 210, 211, 212, 400, 401, -515, -525,
];

/// The methods, whose Invoke leaves VT_EMPTY in pVarResult
/// (`props-win98se-86box.txt`, 10: Refresh, Refresh2 and Stop).
fn is_method(dispid: i32) -> bool {
    matches!(
        dispid,
        100..=106 | DISPID_REFRESH | 300 | 301 | 302 | 500 | 502 | 503
    )
}

/// Whether the DISPPARAMS of a put name their argument
/// DISPID_PROPERTYPUT, as Invoke asks.
fn names_put(cpu: &mut Cpu, p_disp_params: u32) -> bool {
    if p_disp_params == 0 || !cpu.bus.guest_probe(p_disp_params, 16, false) {
        return false;
    }
    let named = cpu.bus.guest_read_32(p_disp_params + 4);
    let count = cpu.bus.guest_read_32(p_disp_params + 12);
    count >= 1
        && cpu.bus.guest_probe(named, 4, false)
        && cpu.bus.guest_read_32(named) as i32 == DISPID_PROPERTYPUT
}

fn write_var_result_empty(cpu: &mut Cpu, p_var_result: u32) {
    if writable(cpu, p_var_result, 16) {
        cpu.bus.guest_fill(p_var_result, 16, 0);
    }
}

fn write_var_result_disp(cpu: &mut Cpu, p_var_result: u32, disp: u32) -> u32 {
    if p_var_result == 0 {
        return S_OK;
    }
    if !writable(cpu, p_var_result, 16) {
        return E_POINTER;
    }
    cpu.bus.guest_fill(p_var_result, 16, 0);
    cpu.bus.guest_write_16(p_var_result, VT_DISPATCH);
    cpu.bus.guest_write_32(p_var_result + 8, disp);
    S_OK
}

fn dispatch_invoke(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let this = args[0];
    let dispid = args[1] as i32;
    let flags = args[4];
    let p_disp_params = args[5];
    let p_var_result = args[6];
    let arg_err = args[8];
    let Some(slot) = lookup(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    let is_put = (flags & (DISPATCH_PROPERTYPUT | 8)) != 0 && (flags & DISPATCH_PROPERTYGET) == 0;
    if is_put {
        if READ_ONLY.contains(&dispid) {
            return Some(DISP_E_BADPARAMCOUNT);
        }
        if !is_method(dispid) && !names_put(cpu, p_disp_params) {
            return Some(DISP_E_PARAMNOTFOUND);
        }
    }
    if is_method(dispid) {
        write_var_result_empty(cpu, p_var_result);
    }
    // GoBack and GoForward with nowhere to go send their events before
    // Invoke returns, so the EXCEPINFO is filled first.
    let stuck = browser(cpu, slot).is_some_and(|b| {
        let (back, forward) = events::can_go(b);
        b.navigated && ((dispid == 100 && !back) || (dispid == 101 && !forward))
    });
    if stuck {
        fill_excepinfo(cpu, args[7], E_FAIL);
        return cannot_go(cpu, slot, DISP_E_EXCEPTION);
    }
    let hr = invoke_member(cpu, slot, this, dispid, is_put, p_disp_params, p_var_result);
    // The argument that couldn't be changed to the property's type: the
    // first (`props-win98se-86box.txt`, 10).
    if hr == Some(variant::DISP_E_TYPEMISMATCH) && writable(cpu, arg_err, 4) {
        cpu.bus.guest_write_32(arg_err, 0);
    }
    // A method that fails: DISP_E_EXCEPTION, with its error in the
    // EXCEPINFO's scode and the rest of it zero (14). 14 shows that for
    // GoBack, GoForward, ClientToWindow, ExecWB and Quit with an EXCEPINFO;
    // the control does the same for every failing method, and with no
    // EXCEPINFO, which weren't probed.
    if is_method(dispid)
        && let Some(code) = hr
        && code & 0x8000_0000 != 0
        && code >> 16 != 0x8002
    {
        fill_excepinfo(cpu, args[7], code);
        return Some(DISP_E_EXCEPTION);
    }
    hr
}

/// The EXCEPINFO at `excep`, if any, of a method that failed with `code`:
/// that in its scode and the rest zero (14 of `props-win98se-86box.txt`).
fn fill_excepinfo(cpu: &mut Cpu, excep: u32, code: u32) {
    if writable(cpu, excep, 32) {
        cpu.bus.guest_fill(excep, 32, 0);
        cpu.bus.guest_write_32(excep + 28, code);
    }
}

fn invoke_member(
    cpu: &mut Cpu,
    slot: usize,
    this: u32,
    dispid: i32,
    is_put: bool,
    p_disp_params: u32,
    p_var_result: u32,
) -> Option<u32> {
    let flag =
        |put: fn(&mut Cpu, &[u32]) -> Option<u32>, get: fn(&WebBrowser) -> bool, cpu: &mut Cpu| {
            if is_put {
                dispatch_put(cpu, this, p_disp_params, VT_BOOL, put)
            } else {
                let v = browser(cpu, slot).is_some_and(|b| get(b));
                Some(write_var_result_bool(cpu, p_var_result, v))
            }
        };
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
            // URL, Flags, TargetFrameName and PostData, by name or place.
            let url = method_arg(cpu, p_disp_params, 0)
                .and_then(|v| read_variant_string(cpu, v))
                .unwrap_or_default();
            let mut rest = [0; 3];
            for (i, at) in rest.iter_mut().enumerate() {
                *at = method_arg(cpu, p_disp_params, i as u32 + 1).unwrap_or(0);
            }
            navigate_with(cpu, slot, &url, rest)
        }
        DISPID_REFRESH | 105 => wb_refresh(cpu, &[this]),
        106 => wb_stop(cpu, &[this]),
        200 => {
            let Some(ptr) = iface_for(cpu, slot, V_WEBBROWSER2) else {
                return Some(E_OUTOFMEMORY);
            };
            if p_var_result != 0
                && let Some(b) = browser(cpu, slot)
            {
                b.refs += 1;
            }
            Some(write_var_result_disp(cpu, p_var_result, ptr))
        }
        // Parent and Container: none (`props-win98se-86box.txt`, 10).
        201 | 202 => Some(write_var_result_disp(cpu, p_var_result, 0)),
        203 => {
            if browser(cpu, slot).is_some_and(|b| b.ready_state == 0) {
                Some(write_var_result_disp(cpu, p_var_result, 0))
            } else {
                cpu.bus
                    .log_string("shdocvw: IDispatch::Invoke(Document) not implemented");
                Some(E_NOTIMPL)
            }
        }
        204 => Some(write_var_result_bool(cpu, p_var_result, false)),
        205 => match document_type(cpu, slot) {
            Some(kind) => Some(write_var_result_bstr(cpu, p_var_result, kind)),
            None => {
                write_var_result_empty(cpu, p_var_result);
                Some(DISP_E_EXCEPTION)
            }
        },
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
        212 => match browser(cpu, slot).filter(|b| b.hwnd != 0).map(|b| b.busy) {
            Some(busy) => Some(write_var_result_bool(cpu, p_var_result, busy)),
            None => {
                write_var_result_empty(cpu, p_var_result);
                Some(DISP_E_EXCEPTION)
            }
        },
        300 => Some(E_FAIL),
        // ClientToWindow fails, and leaves its arguments as they are (14).
        301 => wb_client_to_window(cpu, &[this]),
        302 => {
            let name = method_arg(cpu, p_disp_params, 0)
                .and_then(|v| read_variant_string(cpu, v))
                .unwrap_or_default();
            let value = method_arg(cpu, p_disp_params, 1).map(|at| {
                let mut v = [0u8; 16];
                cpu.bus.guest_read_bytes(at, &mut v);
                v
            });
            put_property_named(cpu, slot, &name, value)
        }
        502 => wb_exec_wb(cpu, &[this]),
        303 => {
            if !writable(cpu, p_var_result, 16) {
                return Some(S_OK);
            }
            let name = method_arg(cpu, p_disp_params, 0)
                .and_then(|v| read_variant_string(cpu, v))
                .unwrap_or_default();
            Some(get_property_named(cpu, slot, &name, p_var_result))
        }
        400 => {
            let path = host_path(cpu);
            Some(write_var_result_bstr(cpu, p_var_result, &path))
        }
        401 => {
            let folder = host_folder(cpu);
            Some(write_var_result_bstr(cpu, p_var_result, &folder))
        }
        402 => flag(wb_put_visible, |b| b.visible, cpu),
        403 => flag(wb_put_status_bar, |b| b.status_bar, cpu),
        // StatusText, Resizable and HWND: DISP_E_EXCEPTION, with VT_EMPTY
        // left in pVarResult (`props-win98se-86box.txt`, 10).
        404 | 556 | -515 => {
            if !is_put {
                write_var_result_empty(cpu, p_var_result);
            }
            Some(DISP_E_EXCEPTION)
        }
        501 => Some(write_var_result_i4(cpu, p_var_result, 0)),
        503 => Some(S_OK),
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
        406 => flag(wb_put_menu_bar, |b| b.menu_bar, cpu),
        407 => flag(wb_put_full_screen, |b| b.full_screen, cpu),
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
        554 => flag(wb_put_theater_mode, |b| b.theater_mode, cpu),
        555 => flag(wb_put_address_bar, |b| b.address_bar, cpu),
        _ => {
            cpu.bus.log_string(&format!(
                "shdocvw: IDispatch::Invoke unknown dispid {dispid} put={is_put}"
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
            return cannot_go(cpu, slot, E_FAIL);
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
            return cannot_go(cpu, slot, E_FAIL);
        }
        let next_pos = b.history_pos + 1;
        b.history.get(next_pos).cloned().map(|u| (u, next_pos))
    };
    if let Some((url, pos)) = target {
        return navigate_to_inner(cpu, slot, &url, false, false, Some(pos));
    }
    Some(E_FAIL)
}

/// GoBack or GoForward that can't go: once the control has navigated,
/// the Back and Forward states come before the call returns `result`
/// (14 of `props-win98se-86box.txt`). 14 calls them through Invoke only;
/// the control does the same for a call through the vtable, which
/// wasn't probed.
fn cannot_go(cpu: &mut Cpu, slot: usize, result: u32) -> Option<u32> {
    if !browser(cpu, slot).is_some_and(|b| b.navigated) {
        return Some(result);
    }
    events::run_now(cpu, slot, events::cannot_go(result))
}

/// The key of Internet Explorer's settings, the user's and the machine's,
/// whose `Start Page` and `Search Page` GoHome and GoSearch go to
/// (`fail-win98se-86box.txt`, 8f and 8g).
const IE_MAIN: &str = "Software\\Microsoft\\Internet Explorer\\Main";

/// Where GoHome and GoSearch go with neither the user's value nor the
/// machine's: what the machine's values of a fresh Windows 98 SE give in
/// English (United States), as 8g shows. Windows wasn't probed without
/// the machine's values.
const HOME_FALLBACK: &str =
    "http://www.microsoft.com/isapi/redir.dll?prd=ie&clcid=0x0409&pver=5.0&ar=home";
const SEARCH_FALLBACK: &str = "http://www.microsoft.com/isapi/redir.dll?prd=ie&ar=iesearch";

/// The page `name` of `IE_MAIN`: the user's value, or without one the
/// machine's, with its `{SUB_*}` parts filled in, or `fallback` without
/// either. With the user's values deleted, 8g shows Windows 98 SE going
/// to the address the machine's start page fills in to, which is also
/// what `HOME_FALLBACK` holds: the probe doesn't tell whether Windows
/// reads the machine's value or has the address built in (#4581).
fn ie_page(cpu: &mut Cpu, name: &str, fallback: &str) -> String {
    use super::registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, string_value};
    if let Some(url) = string_value(cpu, HKEY_CURRENT_USER, IE_MAIN, name)
        .filter(|url| !url.is_empty())
    {
        return url;
    }
    let lcid = super::nls::current(cpu).lcid;
    string_value(cpu, HKEY_LOCAL_MACHINE, IE_MAIN, name)
        .filter(|url| !url.is_empty())
        .map(|url| fill_page_template(&url, lcid))
        .unwrap_or_else(|| fallback.to_string())
}

/// The machine's start page `url` with its parts filled in: the product
/// ("ie"), the locale id `lcid` and the version ("5.0"), as 8g shows them
/// for English (United States), 0x0409. Only that locale was probed, so
/// which locale's id Windows takes (the system's, the user's or Internet
/// Explorer's own language) and how it writes letters in it are guesses
/// (#4581).
fn fill_page_template(url: &str, lcid: u32) -> String {
    url.replace("{SUB_PRD}", "ie")
        .replace("{SUB_CLSID}", &format!("0x{lcid:04x}"))
        .replace("{SUB_PVER}", "5.0")
}

fn wb_go_home(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let url = ie_page(cpu, "Start Page", HOME_FALLBACK);
    navigate_to(cpu, slot, &url, true)
}

fn wb_go_search(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let url = ie_page(cpu, "Search Page", SEARCH_FALLBACK);
    navigate_to(cpu, slot, &url, true)
}

fn wb_navigate(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let url = read_bstr(cpu, args[1]);
    navigate_with(cpu, slot, &url, [args[2], args[3], args[4]])
}

/// The VARIANT that `at` points to, past VT_BYREF | VT_VARIANT.
fn deref_variant(cpu: &mut Cpu, mut at: u32) -> Option<u32> {
    for _ in 0..4 {
        if at == 0 || !cpu.bus.guest_probe(at, 16, false) {
            return None;
        }
        if cpu.bus.guest_read_16(at) != (VT_BYREF | VT_VARIANT) {
            return Some(at);
        }
        at = cpu.bus.guest_read_32(at + 8);
    }
    None
}

/// The number in the VARIANT at `at`, if it holds one.
fn read_variant_i32(cpu: &mut Cpu, at: u32) -> Option<i32> {
    let at = deref_variant(cpu, at)?;
    let value = variant::value(cpu, at).ok()?;
    match variant::change(&value, VT_I4, 0).ok()? {
        variant::Out::Bits(_, bits) => Some(bits as i32),
        _ => None,
    }
}

/// The bytes of PostData: a VT_ARRAY | VT_UI1, maybe by reference.
fn read_post_data(cpu: &mut Cpu, at: u32) -> Option<Vec<u8>> {
    let at = deref_variant(cpu, at)?;
    let vt = cpu.bus.guest_read_16(at);
    let mut array = cpu.bus.guest_read_32(at + 8);
    if vt == (VT_BYREF | 0x2011) {
        if !cpu.bus.guest_probe(array, 4, false) {
            return None;
        }
        array = cpu.bus.guest_read_32(array);
    } else if vt != 0x2011 {
        return None;
    }
    let a = oleaut32::safearray::describe(cpu, array)?;
    let len = a.bounds.first()?.0.saturating_mul(a.element.max(1)) as usize;
    if len > 1 << 20 || !cpu.bus.guest_probe(a.data, len, false) {
        return None;
    }
    let mut bytes = vec![0; len];
    cpu.bus.guest_read_bytes(a.data, &mut bytes);
    Some(bytes)
}

/// Navigate and Navigate2 with their Flags, TargetFrameName and PostData
/// VARIANTs. navOpenInNewWindow (1), `_blank` and a target that names no
/// frame open a new window; a frame's name navigates that frame alone
/// (`events-win98se-86box.txt`, 1i to 1m); navNoHistory (2) takes the
/// current address's place in the history (1d).
fn navigate_with(
    cpu: &mut Cpu,
    slot: usize,
    url: &str,
    [flags, target, post]: [u32; 3],
) -> Option<u32> {
    let flags = read_variant_i32(cpu, flags).unwrap_or(0);
    let target = read_variant_string(cpu, target).unwrap_or_default();
    let nav = Nav {
        push: true,
        replace: flags & 2 != 0,
        post: read_post_data(cpu, post),
        ..Nav::default()
    };
    let t = target.trim().to_ascii_lowercase();
    let base = browser(cpu, slot).map(|b| b.url.clone()).unwrap_or_default();
    let resolved = resolve_url(&base, url, super::nls::ansi(cpu));
    if flags & 1 != 0 || t == "_blank" {
        // NewWindow's frame name is "" (1k, 1m). 1m has no TargetFrameName;
        // with navOpenInNewWindow and one, the control gives "" too, which
        // wasn't probed.
        return navigate_new_window(cpu, slot, &resolved, "", false, &nav);
    }
    if !t.is_empty() && !matches!(t.as_str(), "_self" | "_top" | "_parent") {
        // A frame's name, as the page writes it (1o).
        if !browser(cpu, slot).is_some_and(|b| has_frame(b, target.trim())) {
            return navigate_new_window(cpu, slot, &resolved, target.trim(), false, &nav);
        }
        return navigate_in_frame(cpu, slot, target.trim(), &resolved, &nav);
    }
    navigate(cpu, slot, url, nav)
}

/// Whether the page that is shown has a frame with the key `key`. The
/// saved addresses of the frames tell: the parsed pages (`frame_docs`)
/// aren't kept in a save state, and come back only when the control
/// paints or gets input.
fn has_frame(b: &WebBrowser, key: &str) -> bool {
    b.frame_urls.iter().any(|(k, _)| k == key)
}

fn wb_navigate2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let url = read_variant_string(cpu, args[1]).unwrap_or_default();
    navigate_with(cpu, slot, &url, [args[2], args[3], args[4]])
}

fn wb_refresh(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let cp = super::nls::ansi(cpu);
    let Some((url, title)) = browser(cpu, slot).map(|b| (b.url.clone(), b.title.clone())) else {
        return Some(S_OK);
    };
    if url.is_empty() {
        return Some(S_OK);
    }
    // The page is read again with no BeforeNavigate2, NavigateComplete2
    // or DocumentComplete (`props-win98se-86box.txt`, 10).
    let title = if title.is_empty() {
        event_url(&url, cp)
    } else {
        title
    };
    let mut plan = abandon(cpu, slot);
    plan.extend(events::refresh_plan(&status_url(&url), &title));
    events::start(cpu, slot, plan)
}

/// What a step that stops the navigation under way, Stop or Refresh,
/// does first: the page that was being read goes, with its post data, and
/// ReadyState and Busy become those of the page that is shown.
fn abandon(cpu: &mut Cpu, slot: usize) -> Vec<events::Ev> {
    let mut plan = Vec::new();
    if let Some(b) = browser(cpu, slot) {
        if !b.events.is_empty() {
            let ready = if b.saved_html.is_some() { 4 } else { 0 };
            plan.push(events::state(ready, false));
            b.pending_page = None;
        }
        b.pending_post = None;
    }
    plan
}

fn wb_refresh2(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    wb_refresh(cpu, args)
}

fn wb_stop(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    // A CommandStateChange from the message loop
    // (`props-win98se-86box.txt`, 10); a navigation under way stops.
    let mut plan = abandon(cpu, slot);
    plan.extend(events::stop_plan());
    events::start(cpu, slot, plan)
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
    let Some(kind) = document_type(cpu, slot) else {
        cpu.bus.guest_write_32(args[1], 0);
        return Some(E_FAIL);
    };
    let s = alloc_bstr(cpu, kind);
    if s == 0 {
        return Some(E_OUTOFMEMORY);
    }
    cpu.bus.guest_write_32(args[1], s);
    Some(S_OK)
}

/// The Type of the page that is shown: none before a navigation
/// (`props-win98se-86box.txt`, 10).
fn document_type(cpu: &mut Cpu, slot: usize) -> Option<&'static str> {
    browser(cpu, slot)?
        .saved_html
        .is_some()
        .then_some("Microsoft HTML Document 5.0")
}

/// FullName: the path of the program's file (`props-win98se-86box.txt`,
/// 10).
fn host_path(cpu: &mut Cpu) -> String {
    let p = super::process(cpu);
    p.modules
        .iter()
        .find(|m| m.base == p.image_base)
        .map(|m| m.path.clone())
        .unwrap_or_default()
}

/// Path: the folder of the program's file, with its backslash.
fn host_folder(cpu: &mut Cpu) -> String {
    let path = host_path(cpu);
    match path.rfind('\\') {
        Some(at) => path[..=at].to_string(),
        None => String::new(),
    }
}

fn write_bstr_out(cpu: &mut Cpu, at: u32, text: &str) -> Option<u32> {
    if !writable(cpu, at, 4) {
        return Some(E_POINTER);
    }
    let s = alloc_bstr(cpu, text);
    if s == 0 {
        return Some(E_OUTOFMEMORY);
    }
    cpu.bus.guest_write_32(at, s);
    Some(S_OK)
}

fn wb_get_full_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let path = host_path(cpu);
    write_bstr_out(cpu, args[1], &path)
}

fn wb_get_path(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let folder = host_folder(cpu);
    write_bstr_out(cpu, args[1], &folder)
}

/// get_StatusText: E_FAIL, with NULL written (`props-win98se-86box.txt`).
fn wb_get_status_text(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    cpu.bus.guest_write_32(args[1], 0);
    Some(E_FAIL)
}

fn wb_fail(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(E_FAIL)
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
    // Windows 98 SE keeps the size and place the container gave
    // (`props-win98se-86box.txt`, 10).
    Some(if lookup(cpu, args[0]).is_some() {
        S_OK
    } else {
        E_INVALIDARG
    })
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
    // Windows 98 SE keeps the size and place the container gave
    // (`props-win98se-86box.txt`, 10).
    Some(if lookup(cpu, args[0]).is_some() {
        S_OK
    } else {
        E_INVALIDARG
    })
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
    // Windows 98 SE keeps the size and place the container gave
    // (`props-win98se-86box.txt`, 10).
    Some(if lookup(cpu, args[0]).is_some() {
        S_OK
    } else {
        E_INVALIDARG
    })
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
    // Windows 98 SE keeps the size and place the container gave
    // (`props-win98se-86box.txt`, 10).
    Some(if lookup(cpu, args[0]).is_some() {
        S_OK
    } else {
        E_INVALIDARG
    })
}

/// The title of the page that is open, or its address without one.
fn location_name(cpu: &mut Cpu, slot: usize) -> String {
    browser(cpu, slot)
        .map(|b| {
            let (doc, _) = doc_part(&b.url);
            if b.url.is_empty() {
                String::new()
            } else if is_local_path(doc) {
                // The file's name (`events-win98se-86box.txt`, 1a).
                file_stem(doc)
            } else if doc.to_ascii_lowercase().starts_with("res:") {
                // The error page's title (`fail-win98se-86box.txt`, 8c).
                b.title.clone()
            } else {
                // A network address (8a).
                b.url.clone()
            }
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
    // S_FALSE before a navigation, as LocationURL
    // (`props-win98se-86box.txt`, 10).
    Some(if title.is_empty() { S_FALSE } else { S_OK })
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
    // E_FAIL, with nothing written, before the control is activated
    // (`props-win98se-86box.txt`, 10).
    let Some(busy) = browser(cpu, slot).filter(|b| b.hwnd != 0).map(|b| b.busy) else {
        return Some(E_FAIL);
    };
    cpu.bus
        .guest_write_16(args[1], if busy { VARIANT_TRUE } else { VARIANT_FALSE });
    Some(S_OK)
}

/// ClientToWindow: E_FAIL, its arguments left alone, as Invoke's
/// DISP_E_EXCEPTION with E_FAIL in 14 shows. The vtable's call wasn't
/// probed.
fn wb_client_to_window(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    cpu.bus
        .log_string("shdocvw: IWebBrowser2::ClientToWindow not implemented");
    Some(E_FAIL)
}

/// OLECMDERR_E_NOTSUPPORTED: what ExecWB gives for a command the control
/// doesn't have (14, through Invoke, for the command 9999). The control
/// gives it for every command and through the vtable too; Windows wasn't
/// probed with a command it has. QueryStatusWB gives none as supported.
const OLECMDERR_E_NOTSUPPORTED: u32 = 0x8004_0100;

fn wb_exec_wb(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    cpu.bus
        .log_string("shdocvw: IWebBrowser2::ExecWB not implemented");
    Some(OLECMDERR_E_NOTSUPPORTED)
}

fn wb_put_property(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let name = read_bstr(cpu, args[1]);
    // The VARIANT comes by value: its 16 bytes are the last 4 arguments.
    let mut value = [0u8; 16];
    for (i, word) in args[2..6].iter().enumerate() {
        value[4 * i..4 * i + 4].copy_from_slice(&word.to_le_bytes());
    }
    put_property_named(cpu, slot, &name, Some(value))
}

/// A value that PutProperty stored: the property's name, the value's
/// VARIANT type, and its bytes: a BSTR's characters, a DECIMAL's 16
/// bytes, or the bytes of any other type's value.
type Property = (String, u16, Vec<u8>);

const VT_DECIMAL: u16 = 14;

/// How many bytes a value of the VARIANT type `vt` has, of the types
/// that PutProperty keeps besides VT_BSTR and VT_DECIMAL: numbers, dates,
/// VT_BOOL, VT_ERROR, VT_EMPTY and VT_NULL.
fn kept_size(vt: u16) -> Option<usize> {
    Some(match vt {
        0 | 1 => 0,                      // VT_EMPTY, VT_NULL
        16 | 17 => 1,                    // VT_I1, VT_UI1
        2 | 11 | 18 => 2,                // VT_I2, VT_BOOL, VT_UI2
        3 | 4 | 10 | 19 | 22 | 23 => 4, // VT_I4, VT_R4, VT_ERROR, VT_UI4, VT_INT, VT_UINT
        5..=7 | 20 | 21 => 8,            // VT_R8, VT_CY, VT_DATE, VT_I8, VT_UI8
        _ => return None,
    })
}

/// The type PutProperty keeps a NULL BSTR under, so that GetProperty
/// gives NULL back: VT_BSTR with VT_RESERVED, which no VARIANT it is
/// handed carries.
const NULL_BSTR_KEPT: u16 = VT_BSTR | 0x8000;

/// The characters of the BSTR `s` (not NULL), as many bytes as its
/// length gives, or None for one that can't be read or is over 16 MB.
fn bstr_bytes(cpu: &mut Cpu, s: u32) -> Option<Vec<u8>> {
    if s < 4 || !cpu.bus.guest_probe(s - 4, 4, false) {
        return None;
    }
    let len = cpu.bus.guest_read_32(s - 4) as usize;
    if len > 1 << 24 || !cpu.bus.guest_probe(s, len, false) {
        return None;
    }
    let mut bytes = vec![0; len];
    cpu.bus.guest_read_bytes(s, &mut bytes);
    Some(bytes)
}

/// The value of the VARIANT whose 16 bytes are `v`, as PutProperty keeps
/// it: a copy, with that of a VT_BYREF one read from where it points
/// (Windows wasn't probed with a VT_BYREF value), and a NULL BSTR as
/// `NULL_BSTR_KEPT`. None for a value it doesn't keep: an interface, an
/// array, a record, or a pointer or string that can't be read.
fn property_value(cpu: &mut Cpu, mut v: [u8; 16]) -> Option<(u16, Vec<u8>)> {
    for _ in 0..4 {
        let vt = u16::from_le_bytes([v[0], v[1]]);
        let ptr = u32::from_le_bytes([v[8], v[9], v[10], v[11]]);
        let byref = vt & VT_BYREF != 0;
        let base = vt & !VT_BYREF;
        if byref && base == VT_VARIANT {
            if !cpu.bus.guest_probe(ptr, 16, false) {
                return None;
            }
            cpu.bus.guest_read_bytes(ptr, &mut v);
            continue;
        }
        if byref && !cpu.bus.guest_probe(ptr, 4, false) {
            return None;
        }
        return match base {
            VT_BSTR => {
                let s = if byref { cpu.bus.guest_read_32(ptr) } else { ptr };
                if s == 0 {
                    return Some((NULL_BSTR_KEPT, Vec::new()));
                }
                Some((VT_BSTR, bstr_bytes(cpu, s)?))
            }
            VT_DECIMAL => {
                let mut d = v;
                if byref {
                    if !cpu.bus.guest_probe(ptr, 16, false) {
                        return None;
                    }
                    cpu.bus.guest_read_bytes(ptr, &mut d);
                }
                Some((VT_DECIMAL, d.to_vec()))
            }
            _ => {
                let size = kept_size(base)?;
                if byref && size == 0 {
                    return None;
                }
                let mut bytes = vec![0; size];
                if byref {
                    if !cpu.bus.guest_probe(ptr, size, false) {
                        return None;
                    }
                    cpu.bus.guest_read_bytes(ptr, &mut bytes);
                } else {
                    bytes.copy_from_slice(&v[8..8 + size]);
                }
                Some((base, bytes))
            }
        };
    }
    None
}

/// Put a copy of the stored value `vt` and `bytes` in the VARIANT at
/// `at`, a new BSTR for a string, which the caller frees.
fn write_property(cpu: &mut Cpu, at: u32, vt: u16, bytes: &[u8]) -> u32 {
    cpu.bus.guest_fill(at, 16, 0);
    match vt {
        NULL_BSTR_KEPT => {
            cpu.bus.guest_write_16(at, VT_BSTR);
            return S_OK;
        }
        VT_BSTR => {
            let s = oleaut32::bstr_of_bytes(cpu, bytes);
            if s == 0 {
                return E_OUTOFMEMORY;
            }
            cpu.bus.guest_write_32(at + 8, s);
        }
        // The DECIMAL fills the VARIANT but for the type.
        VT_DECIMAL => cpu.bus.guest_write_bytes(at, bytes),
        _ => cpu.bus.guest_write_bytes(at + 8, bytes),
    }
    cpu.bus.guest_write_16(at, vt);
    S_OK
}

/// GetProperty's value of the property `name` in the VARIANT at `at`: a
/// copy of what PutProperty stored, or VT_EMPTY for none.
fn get_property_named(cpu: &mut Cpu, slot: usize, name: &str, at: u32) -> u32 {
    let stored = browser(cpu, slot)
        .and_then(|b| b.properties.iter().find(|p| p.0 == name).cloned());
    match stored {
        Some((_, vt, bytes)) => write_property(cpu, at, vt, &bytes),
        None => {
            cpu.bus.guest_fill(at, 16, 0);
            S_OK
        }
    }
}

/// PutProperty keeps the value `value` (the VARIANT's 16 bytes, None for
/// no value) under the property's name `name`, in place of the one it
/// had, for GetProperty to give, as exdisp.idl's IWebBrowserApp says. A
/// value of a type it doesn't keep (`property_value`) leaves the
/// property without one, so GetProperty gives VT_EMPTY. Windows wasn't
/// probed for what GetProperty gives; whether names match letter for
/// letter, as here, is a guess.
///
/// It then sends PropertyChange with the property's name before it
/// returns (`props-win98se-86box.txt`, 14, a call through Invoke; the
/// control does the same through the vtable, which wasn't probed).
fn put_property_named(
    cpu: &mut Cpu,
    slot: usize,
    name: &str,
    value: Option<[u8; 16]>,
) -> Option<u32> {
    let kept = value.and_then(|v| property_value(cpu, v));
    if kept.is_none() && value.is_some() {
        cpu.bus
            .log_string("shdocvw: PutProperty: a value of this type isn't kept");
    }
    if let Some(b) = browser(cpu, slot) {
        b.properties.retain(|p| p.0 != name);
        if let Some((vt, bytes)) = kept {
            b.properties.push((name.to_string(), vt, bytes));
        }
    }
    let steps = vec![
        events::Ev {
            kind: events::PROPERTY,
            text: name.to_string(),
            ..events::Ev::default()
        },
        events::Ev {
            kind: events::RETURN,
            ..events::Ev::default()
        },
    ];
    events::run_now(cpu, slot, steps)
}

fn wb_quit(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    // WebBrowser ActiveX control returns E_FAIL for Quit (probe-webbrowser).
    Some(E_FAIL)
}

fn wb_get_property(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[2], 16) {
        return Some(E_POINTER);
    }
    let name = read_bstr(cpu, args[1]);
    Some(get_property_named(cpu, slot, &name, args[2]))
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

/// A put that fires the property's event, OnVisible (254) and the like,
/// with the value as the program gave it (`props-win98se-86box.txt`, 10).
fn put_vbool_event(
    cpu: &mut Cpu,
    args: &[u32],
    dispid: i32,
    f: impl FnOnce(&mut WebBrowser, bool),
) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if let Some(b) = browser(cpu, slot) {
        f(b, (args[1] as u16) != 0);
    }
    events::fire_property(cpu, slot, dispid, args[1] as u16)
}

fn wb_get_visible(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.visible)
}
fn wb_put_visible(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // The value is kept, and the window stays as it is
    // (`props-win98se-86box.txt`, 10).
    put_vbool_event(cpu, args, 254, |b, v| b.visible = v)
}
fn wb_get_status_bar(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.status_bar)
}
fn wb_put_status_bar(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_vbool_event(cpu, args, 257, |b, v| b.status_bar = v)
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
    // Any value but 0 reads back as -1 (`props-win98se-86box.txt`, 10).
    put_vbool_event(cpu, args, 255, |b, v| b.tool_bar = -(v as i32))
}
fn wb_get_menu_bar(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.menu_bar)
}
fn wb_put_menu_bar(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_vbool_event(cpu, args, 256, |b, v| b.menu_bar = v)
}
fn wb_get_full_screen(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.full_screen)
}
fn wb_put_full_screen(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_vbool_event(cpu, args, 258, |b, v| b.full_screen = v)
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
    // E_FAIL, with nothing written, before the control is activated
    // (`props-win98se-86box.txt`, 10).
    let active = lookup(cpu, args[0])
        .and_then(|slot| browser(cpu, slot))
        .is_some_and(|b| b.hwnd != 0);
    if !active {
        return Some(E_FAIL);
    }
    get_vbool(cpu, args, |b| b.register_as_drop_target)
}
fn wb_put_register_as_drop_target(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_vbool(cpu, args, |b, v| b.register_as_drop_target = v)
}
fn wb_get_theater_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.theater_mode)
}
fn wb_put_theater_mode(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_vbool_event(cpu, args, 260, |b, v| b.theater_mode = v)
}
fn wb_get_address_bar(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    get_vbool(cpu, args, |b| b.address_bar)
}
fn wb_put_address_bar(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    put_vbool_event(cpu, args, 261, |b, v| b.address_bar = v)
}
fn wb_get_resizable(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    // `props-win98se-86box.txt`, 10: E_NOTIMPL, with nothing written.
    Some(E_NOTIMPL)
}
fn wb_put_resizable(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(E_NOTIMPL)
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

/// IsDirty: S_OK once a navigation has shown a page, S_FALSE before
/// (`props-win98se-86box.txt`, 11: s3 and s4).
fn persist_is_dirty(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let dirty = lookup(cpu, args[0])
        .and_then(|slot| browser(cpu, slot))
        .is_some_and(|b| b.saved_html.is_some());
    Some(if dirty { S_OK } else { S_FALSE })
}

/// GetSizeMax: 8224 bytes, before and after a navigation
/// (`props-win98se-86box.txt`, 11).
fn persist_get_size_max(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !writable(cpu, args[1], 8) {
        return Some(E_POINTER);
    }
    cpu.bus.guest_write_32(args[1], 8224);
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
    // GUIDKIND_DEFAULT_SOURCE_DISP_IID == 1. Other kinds give E_FAIL,
    // with a zero GUID written (`props-win98se-86box.txt`, 11).
    if args[1] != 1 {
        if !Guid::new(0, 0, 0, [0; 8]).write(cpu, args[2]) {
            return Some(E_POINTER);
        }
        return Some(E_FAIL);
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
    let Some(cp) = connection_point(cpu, slot, kind) else {
        return Some(E_OUTOFMEMORY);
    };
    cpu.bus.guest_write_32(out, cp);
    Some(S_OK)
}

/// The connection point of the kind `kind`, with a reference for the
/// caller.
fn connection_point(cpu: &mut Cpu, slot: usize, kind: u32) -> Option<u32> {
    let existing = browser(cpu, slot)?.cp_ifaces[kind as usize];
    let cp = if existing != 0 {
        existing
    } else {
        let p = com::new_interface(cpu, dll(), V_CP, (slot + 1) as u32, 4)?;
        cpu.bus.guest_write_32(p + com::HEADER, kind);
        if let Some(b) = browser(cpu, slot) {
            b.cp_ifaces[kind as usize] = p;
        }
        p
    };
    browser(cpu, slot)?.refs += 1;
    Some(cp)
}

// --- IEnumConnectionPoints ---

const IID_IENUMCONNECTIONPOINTS: Guid = Guid::new(
    0xB196_B285,
    0xBAB4,
    0x101A,
    [0xB6, 0x9C, 0x00, 0xAA, 0x00, 0x34, 0x1D, 0x07],
);

/// The connection points that EnumConnectionPoints gives, in its order
/// (`props-win98se-86box.txt`, 11).
const ENUM_ORDER: [u32; 3] = [CP_EVENTS2, CP_EVENTS, CP_PROP];

/// A new enumerator at `pos`, which holds a reference to the control.
/// Its data: the place, then its own references.
fn new_enum(cpu: &mut Cpu, slot: usize, pos: u32) -> Option<u32> {
    let p = com::new_interface(cpu, dll(), V_ENUMCP, (slot + 1) as u32, 8)?;
    cpu.bus.guest_write_32(p + com::HEADER, pos);
    cpu.bus.guest_write_32(p + com::HEADER + 4, 1);
    browser(cpu, slot)?.refs += 1;
    Some(p)
}

fn enum_lookup(cpu: &mut Cpu, this: u32) -> Option<usize> {
    let (v, id) = com::interface_of(cpu, dll(), this)?;
    if v != V_ENUMCP {
        return None;
    }
    let slot = (id as usize).checked_sub(1)?;
    state(cpu).browsers.get(slot)?.as_ref()?;
    Some(slot)
}

fn cpc_enum_connection_points(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let Some(e) = new_enum(cpu, slot, 0) else {
        return Some(E_OUTOFMEMORY);
    };
    cpu.bus.guest_write_32(args[1], e);
    Some(S_OK)
}

fn enum_query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if enum_lookup(cpu, args[0]).is_none() {
        return Some(E_INVALIDARG);
    }
    let out = args[2];
    if !writable(cpu, out, 4) {
        return Some(E_POINTER);
    }
    cpu.bus.guest_write_32(out, 0);
    let Some(iid) = Guid::read(cpu, args[1]) else {
        return Some(E_INVALIDARG);
    };
    if iid != com::IID_IUNKNOWN && iid != IID_IENUMCONNECTIONPOINTS {
        return Some(E_NOINTERFACE);
    }
    enum_add_ref(cpu, args);
    cpu.bus.guest_write_32(out, args[0]);
    Some(S_OK)
}

fn enum_add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    enum_lookup(cpu, args[0])?;
    let at = args[0] + com::HEADER + 4;
    let refs = cpu.bus.guest_read_32(at) + 1;
    cpu.bus.guest_write_32(at, refs);
    Some(refs)
}

fn enum_release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = enum_lookup(cpu, args[0]) else {
        return Some(0);
    };
    let at = args[0] + com::HEADER + 4;
    let refs = cpu.bus.guest_read_32(at).saturating_sub(1);
    cpu.bus.guest_write_32(at, refs);
    if refs > 0 {
        return Some(refs);
    }
    com::free_interface(cpu, args[0]);
    release_slot(cpu, slot).map(|_| 0)
}

fn enum_next(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = enum_lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    let (count, out, fetched_at) = (args[1], args[2], args[3]);
    if count == 0 || !writable(cpu, out, 4 * count.min(3) as usize) {
        return Some(E_POINTER);
    }
    let at = args[0] + com::HEADER;
    let mut pos = cpu.bus.guest_read_32(at);
    let mut fetched = 0;
    while fetched < count && (pos as usize) < ENUM_ORDER.len() {
        let Some(cp) = connection_point(cpu, slot, ENUM_ORDER[pos as usize]) else {
            return Some(E_OUTOFMEMORY);
        };
        cpu.bus.guest_write_32(out + 4 * fetched, cp);
        fetched += 1;
        pos += 1;
    }
    cpu.bus.guest_write_32(at, pos);
    if writable(cpu, fetched_at, 4) {
        cpu.bus.guest_write_32(fetched_at, fetched);
    }
    Some(if fetched == count { S_OK } else { S_FALSE })
}

fn enum_skip(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if enum_lookup(cpu, args[0]).is_none() {
        return Some(E_INVALIDARG);
    }
    let at = args[0] + com::HEADER;
    let pos = cpu.bus.guest_read_32(at).saturating_add(args[1]);
    let end = ENUM_ORDER.len() as u32;
    cpu.bus.guest_write_32(at, pos.min(end));
    Some(if pos <= end { S_OK } else { S_FALSE })
}

fn enum_reset(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if enum_lookup(cpu, args[0]).is_none() {
        return Some(E_INVALIDARG);
    }
    cpu.bus.guest_write_32(args[0] + com::HEADER, 0);
    Some(S_OK)
}

fn enum_clone(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(slot) = enum_lookup(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let pos = cpu.bus.guest_read_32(args[0] + com::HEADER);
    let Some(e) = new_enum(cpu, slot, pos) else {
        return Some(E_OUTOFMEMORY);
    };
    cpu.bus.guest_write_32(args[1], e);
    Some(S_OK)
}

// --- A frame's WebBrowser object ---

/// The control and the key of the frame whose object `this` is.
fn frame_lookup(cpu: &mut Cpu, this: u32) -> Option<(usize, String)> {
    let (v, id) = com::interface_of(cpu, dll(), this)?;
    if v != V_FRAME {
        return None;
    }
    let slot = (id as usize).checked_sub(1)?;
    let b = state(cpu).browsers.get(slot)?.as_ref()?;
    let key = b.frame_objs.iter().find(|(_, p)| *p == this)?.0.clone();
    Some((slot, key))
}

fn frame_query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((slot, _)) = frame_lookup(cpu, args[0]) else {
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
    // The interfaces of a WebBrowser that its IWebBrowser2 is.
    if iid_to_vtable(&iid) != Some(V_WEBBROWSER2) {
        return Some(E_NOINTERFACE);
    }
    browser(cpu, slot)?.refs += 1;
    cpu.bus.guest_write_32(out, args[0]);
    Some(S_OK)
}

fn frame_add_ref(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((slot, _)) = frame_lookup(cpu, args[0]) else {
        return Some(0);
    };
    let b = browser(cpu, slot)?;
    b.refs += 1;
    Some(b.refs)
}

fn frame_release(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some((slot, _)) = frame_lookup(cpu, args[0]) else {
        return Some(0);
    };
    release_slot(cpu, slot)
}

/// The address that the frame `key` shows, or the one it is going to
/// show while the page of its frameset is read.
fn frame_url(b: &WebBrowser, key: &str) -> String {
    let find = |urls: &[(String, String)]| {
        urls.iter()
            .find(|(k, _)| k == key)
            .map(|(_, u)| u.clone())
    };
    find(&b.frame_urls)
        .or_else(|| b.pending_page.as_ref().and_then(|p| find(&p.frames.urls)))
        .unwrap_or_default()
}

/// A frame's LocationURL and LocationName: those that the control gives
/// for its own page at that address.
fn frame_location(cpu: &mut Cpu, this: u32) -> Option<(String, String)> {
    let (slot, key) = frame_lookup(cpu, this)?;
    let cp = super::nls::ansi(cpu);
    let url = frame_url(browser(cpu, slot)?, &key);
    let (doc, _) = doc_part(&url);
    let name = if is_local_path(doc) {
        file_stem(doc)
    } else {
        url.clone()
    };
    Some((format_location_url(&url, cp), name))
}

/// A string member of a frame: S_FALSE when it is empty, as the
/// control's own (`props-win98se-86box.txt`, 10).
fn frame_get_string(cpu: &mut Cpu, args: &[u32], name: bool) -> Option<u32> {
    let Some((url, title)) = frame_location(cpu, args[0]) else {
        return Some(E_INVALIDARG);
    };
    if !writable(cpu, args[1], 4) {
        return Some(E_POINTER);
    }
    let text = if name { title } else { url };
    let s = alloc_bstr(cpu, &text);
    if s == 0 {
        return Some(E_OUTOFMEMORY);
    }
    cpu.bus.guest_write_32(args[1], s);
    Some(if text.is_empty() { S_FALSE } else { S_OK })
}

fn frame_get_location_name(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    frame_get_string(cpu, args, true)
}

fn frame_get_location_url(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    frame_get_string(cpu, args, false)
}

/// The members of IWebBrowser2 have their dispids, and their parameters
/// their places, as the control's own.
fn frame_get_ids_of_names(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    dispatch_get_ids_of_names(cpu, args)
}

/// LocationName, LocationURL and Document (none: a frame's document is
/// #4462's) can be read; the other members are E_NOTIMPL.
fn frame_invoke(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (this, dispid, flags, result) = (args[0], args[1] as i32, args[4], args[6]);
    let Some((url, name)) = frame_location(cpu, this) else {
        return Some(E_INVALIDARG);
    };
    if wb_dispid_by_name_of(dispid).is_none() {
        return Some(DISP_E_MEMBERNOTFOUND);
    }
    if flags & DISPATCH_PROPERTYGET == 0 || !matches!(dispid, 203 | 210 | 211) {
        return Some(E_NOTIMPL);
    }
    Some(match dispid {
        203 => write_var_result_disp(cpu, result, 0),
        210 => write_var_result_bstr(cpu, result, &name),
        _ => write_var_result_bstr(cpu, result, &url),
    })
}

// --- IOleObject::GetUserType ---

/// "Microsoft Web Browser" for each form (`props-win98se-86box.txt`, 11),
/// in memory from CoTaskMemAlloc.
fn ole_get_user_type(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let out = args[2];
    if !writable(cpu, out, 4) {
        return Some(E_POINTER);
    }
    let text: Vec<u16> = "Microsoft Web Browser".encode_utf16().chain([0]).collect();
    let at = ole32::task_alloc(cpu, 2 * text.len() as u32);
    if at == 0 {
        cpu.bus.guest_write_32(out, 0);
        return Some(E_OUTOFMEMORY);
    }
    for (i, unit) in text.iter().enumerate() {
        cpu.bus.guest_write_16(at + 2 * i as u32, *unit);
    }
    cpu.bus.guest_write_32(out, at);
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

/// What a navigation asks for besides its address.
#[derive(Clone, Debug, Default)]
struct Nav {
    /// The new address goes in the history after the current one.
    push: bool,
    /// The control's window gets the focus first (a click).
    focus: bool,
    /// GoBack and GoForward: the place in the history it goes to.
    target: Option<usize>,
    /// navNoHistory (2): the new address takes the current one's place.
    replace: bool,
    /// The program's post data.
    post: Option<Vec<u8>>,
    /// A click on a link: the address that the status text shows first.
    hover: Option<String>,
}

fn navigate_to(cpu: &mut Cpu, slot: usize, raw_url: &str, push_history: bool) -> Option<u32> {
    let nav = Nav {
        push: push_history,
        ..Nav::default()
    };
    navigate(cpu, slot, raw_url, nav)
}

fn navigate_to_inner(
    cpu: &mut Cpu,
    slot: usize,
    raw_url: &str,
    push_history: bool,
    focus_hwnd: bool,
    target_history_pos: Option<usize>,
) -> Option<u32> {
    let nav = Nav {
        push: push_history,
        focus: focus_hwnd,
        target: target_history_pos,
        ..Nav::default()
    };
    navigate(cpu, slot, raw_url, nav)
}

/// Whether `url` is a network address, which can't be reached.
fn is_network(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    ["http:", "https:", "ftp:", "mailto:"]
        .iter()
        .any(|s| lower.starts_with(s))
}

/// Whether `url` is a path on a drive.
fn is_local_path(url: &str) -> bool {
    url.len() >= 2 && url.as_bytes()[1] == b':' && url.as_bytes()[0].is_ascii_alphabetic()
}

/// `url` up to its `#`, and what follows it (empty after a bare `#`).
fn doc_part(url: &str) -> (&str, Option<&str>) {
    match url.find('#') {
        Some(at) => (&url[..at], Some(&url[at + 1..])),
        None => (url, None),
    }
}

/// The address the control keeps for `url`: a `file:` URL becomes its
/// path, with the fragment kept, and an http, https or ftp address with
/// no path gets "/" (`with_root_path`).
fn stored_url(url: &str, cp: super::nls::CodePage) -> String {
    let is_file = url
        .as_bytes()
        .get(..5)
        .is_some_and(|b| b.eq_ignore_ascii_case(b"file:"));
    if !is_file {
        return with_root_path(url);
    }
    let path = url_to_win_path(url, cp);
    match url.find('#') {
        Some(at) => format!("{path}{}", &url[at..]),
        None => path,
    }
}

/// `url` with "/" after its host when it is an http, https or ftp address
/// with nothing after the host: GoHome to the start page
/// "http://www.msn.com" sends BeforeNavigate2, NavigateComplete2 and
/// LocationURL with "http://www.msn.com/" (8d of
/// `fail-win98se-86box.txt`). That is the only form probed, so an address
/// with a path, query or fragment, or a backslash anywhere after the
/// scheme, stays as it is. RFC 3986 (6.2.3), which makes an empty path of
/// these schemes "/", is where to look for what other forms might do.
fn with_root_path(url: &str) -> String {
    let lower = url.to_ascii_lowercase();
    let Some(scheme) = ["http://", "https://", "ftp://"]
        .into_iter()
        .find(|s| lower.starts_with(s))
    else {
        return url.to_string();
    };
    let rest = &url[scheme.len()..];
    if rest.is_empty() || rest.contains(['/', '?', '#', '\\']) {
        return url.to_string();
    }
    format!("{url}/")
}

/// The address the events carry for the stored address `url`: a path as
/// the program gave it, or its `file:///` form with a fragment, as
/// `click-win98se-86box.txt` (7b) shows.
fn event_url(url: &str, cp: super::nls::CodePage) -> String {
    if url.contains('#') && is_local_path(url) {
        format_location_url(url, cp)
    } else {
        url.to_string()
    }
}

/// The address in the status texts: `file://` and the path for a file.
fn status_url(url: &str) -> String {
    let (doc, _) = doc_part(url);
    if is_local_path(doc) {
        format!("file://{doc}")
    } else {
        doc.to_string()
    }
}

/// A file's name without its extension, which the first TitleChange and
/// LocationName give (`events-win98se-86box.txt`, 1a).
fn file_stem(path: &str) -> String {
    let (doc, _) = doc_part(path);
    let name = doc.rsplit(['\\', '/']).next().unwrap_or(doc);
    match name.rfind('.') {
        Some(at) if at > 0 => name[..at].to_string(),
        _ => name.to_string(),
    }
}

/// The host part of a network address.
fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#'])
        .next()
        .unwrap_or(rest)
        .to_string()
}

/// The page shown for an address that can't be reached, with a title at
/// the places Windows' own has one (`fail-win98se-86box.txt`, 8a to 8c),
/// which programs read through LocationName. Its words are ours.
fn error_page() -> Page {
    let html = format!(
        concat!(
            "<html><head><title>{}</title></head>",
            "<body bgcolor=\"#ffffff\" text=\"#000000\">",
            "<font face=\"Arial\" size=\"3\"><b>Nothing to show here</b></font><br><br>",
            "<font face=\"Arial\" size=\"2\">",
            "The page at this address could not be read.</font>",
            "</body></html>",
        ),
        events::CANNOT_FIND
    );
    Page {
        raw_html: html.into_bytes(),
        ..Page::default()
    }
}

/// The address of the error page for the missing file `path`
/// (`fail-win98se-86box.txt`, 8c).
fn missing_file_url(path: &str) -> String {
    format!("{}#file://{path}", events::ERROR_PAGE)
}

fn navigate(cpu: &mut Cpu, slot: usize, raw_url: &str, nav: Nav) -> Option<u32> {
    let base_url = browser(cpu, slot)
        .map(|b| b.url.clone())
        .unwrap_or_default();
    let cp = super::nls::ansi(cpu);
    let resolved = resolve_url(&base_url, raw_url, cp);
    if resolved.to_ascii_lowercase().starts_with("javascript:") {
        if nav.focus
            && let Some(hwnd) = browser(cpu, slot).map(|b| b.hwnd).filter(|&h| h != 0)
        {
            return task::start(cpu, task::SHDOCVW, vec![K_MOVE, hwnd, SW_SHOW, 2], 0);
        }
        return Some(S_OK);
    }
    let stored = stored_url(&resolved, cp);
    let (new_doc, _) = doc_part(&stored);
    let (cur_doc, _) = doc_part(&base_url);
    let shown = browser(cpu, slot).is_some_and(|b| b.doc.is_some() || b.saved_html.is_some());
    let jump = stored.contains('#')
        && (nav.push || nav.target.is_some())
        && !cur_doc.is_empty()
        && new_doc.eq_ignore_ascii_case(cur_doc)
        && shown;
    let (first, offline, ready, shown_url) = {
        let Some(b) = browser(cpu, slot) else {
            return Some(S_OK);
        };
        let first = !b.navigated;
        b.navigated = true;
        b.pending_nav_url = stored.clone();
        b.pending_nav_push_history = nav.push;
        b.pending_nav_history_pos = nav.target;
        b.pending_nav_replace = nav.replace;
        b.pending_post = post_for(b, nav.post.clone());
        b.pending_page = None;
        let shown_url = b.saved_html.is_some().then(|| event_url(&b.url, cp));
        (first, b.offline, b.ready_state as i32, shown_url)
    };
    let target = file_target(&stored, cp);
    let lower = stored.to_ascii_lowercase();
    let plan = if jump {
        events::fragment_plan(&target)
    } else if lower.starts_with("mailto:") {
        events::mail_plan(&target.event_url, first)
    } else if lower.starts_with("ftp:") {
        // COMMIT reads its page, a blank one (`fetch_page`), also after a
        // save state loads.
        events::ftp_plan(&target.event_url, first)
    } else if is_network(&stored) {
        if let Some(b) = browser(cpu, slot) {
            b.pending_page = Some(Box::new(error_page()));
        }
        let detect = !offline && !std::mem::replace(&mut state(cpu).proxy_detected, true);
        let ev = &target.event_url;
        events::network_plan(ev, &host_of(&stored), !offline, detect, first)
    } else {
        // The file is read once BeforeNavigate2 has returned, from the
        // message loop for all but the first navigation
        // (`events-win98se-86box.txt`, 1b): `READ` plans the rest from
        // what it holds.
        let history = nav.target.is_some();
        let plan = if history {
            events::history_plan(&target)
        } else {
            events::load_plan(&target, first)
        };
        let flags = [
            (first, events::READ_FIRST),
            (history, events::READ_HISTORY),
            (shown_url.is_some(), events::READ_SHOWN),
        ]
        .iter()
        .filter(|(on, _)| *on)
        .fold(0, |all, (_, flag)| all | flag);
        let read = events::Ev {
            kind: events::READ,
            a: ready,
            b: flags,
            text: shown_url.unwrap_or_default(),
            ..events::Ev::default()
        };
        events::read_first(plan, read)
    };
    let steps = with_click(plan, &nav);
    events::start(cpu, slot, steps)
}

/// The post data that a navigation sends: its own, or with none that of
/// the last navigation if its BeforeNavigate2 was cancelled. Any other
/// navigation's is gone.
fn post_for(b: &mut WebBrowser, own: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let kept = b.kept_post.take();
    own.or(kept)
}

/// What the events of a navigation to `stored` name, before its page is
/// read.
fn file_target(stored: &str, cp: super::nls::CodePage) -> events::Target {
    let ev = event_url(stored, cp);
    let (doc, _) = doc_part(stored);
    events::Target {
        status_url: status_url(stored),
        name: if is_local_path(doc) {
            file_stem(doc)
        } else {
            ev.clone()
        },
        event_url: ev,
        title: String::new(),
        frames: Vec::new(),
    }
}

/// `READ`: read the file that the navigation under way goes to, and put
/// the steps that follow its BeforeNavigate2 first in the list: those of
/// its page, or of the error page if it can't be read (8c of
/// `fail-win98se-86box.txt`).
fn read_rest(cpu: &mut Cpu, slot: usize, e: &events::Ev) {
    let cp = super::nls::ansi(cpu);
    let Some(stored) = browser(cpu, slot).map(|b| b.pending_nav_url.clone()) else {
        return;
    };
    let (doc, _) = doc_part(&stored);
    let doc = doc.to_string();
    let mut target = file_target(&stored, cp);
    let first = e.b & events::READ_FIRST != 0;
    let plan = match fetch_page(cpu, &doc) {
        Ok(page) => {
            target.title = match page.doc.title.as_str() {
                "" => target.event_url.clone(),
                title => title.to_string(),
            };
            target.frames = page
                .frames
                .urls
                .iter()
                .map(|(key, url)| (key.clone(), event_url(url, cp)))
                .collect();
            if let Some(b) = browser(cpu, slot) {
                b.pending_page = Some(Box::new(page));
            }
            if e.b & events::READ_HISTORY != 0 {
                events::history_plan(&target)
            } else {
                events::load_plan(&target, first)
            }
        }
        Err(()) => {
            let shown = (e.b & events::READ_SHOWN != 0).then_some(e.text.as_str());
            let error_url = missing_file_url(&doc);
            events::missing_plan(&target.event_url, shown, e.a, &error_url, first)
        }
    };
    if let Some(b) = browser(cpu, slot) {
        for (i, step) in events::rest_of(plan).into_iter().enumerate() {
            b.events.insert(i, step);
        }
    }
}

/// `plan`, after the status texts of a click and the focus.
fn with_click(plan: Vec<events::Ev>, nav: &Nav) -> Vec<events::Ev> {
    let mut steps = Vec::new();
    if nav.focus {
        steps.push(events::Ev {
            kind: events::FOCUS,
            ..events::Ev::default()
        });
    }
    if let Some(hover) = &nav.hover {
        // `click-win98se-86box.txt` (7a): the mouse over the link.
        for text in ["", hover, hover] {
            steps.push(events::Ev {
                kind: events::STATUS,
                text: text.to_string(),
                ..events::Ev::default()
            });
        }
    }
    let jumps = plan.iter().any(|e| e.kind == events::JUMP);
    for e in plan {
        let done = e.kind == events::DOC_DONE;
        steps.push(e);
        if done && jumps && nav.hover.is_some() {
            // 7b: a click on a link to a place in the page clears the
            // status text after DocumentComplete, as the page has moved
            // under the mouse and the link isn't under it any more.
            steps.push(events::Ev {
                kind: events::STATUS,
                ..events::Ev::default()
            });
        }
    }
    steps
}

/// A navigation of the frame `frame` of the frameset that is shown
/// (`events-win98se-86box.txt`, 1i).
fn navigate_in_frame(
    cpu: &mut Cpu,
    slot: usize,
    frame: &str,
    resolved: &str,
    nav: &Nav,
) -> Option<u32> {
    let cp = super::nls::ansi(cpu);
    let stored = stored_url(resolved, cp);
    let plan = events::frame_plan(frame, &frame_target(&stored, cp), &stored);
    // The navigation of the page, if one is under way, goes on after it.
    events::insert(cpu, slot, with_click(plan, nav))
}

/// What the events of a frame's navigation to `stored` name.
fn frame_target(stored: &str, cp: super::nls::CodePage) -> events::Target {
    events::Target {
        event_url: event_url(stored, cp),
        status_url: status_url(stored),
        ..events::Target::default()
    }
}

/// A navigation to a new window: NewWindow2, which gives the object that
/// a sink returns the address `url`, and no navigation of the control (1j
/// to 1m and `click-win98se-86box.txt`, 7c). A window of its own is
/// #4461's.
fn navigate_new_window(
    cpu: &mut Cpu,
    slot: usize,
    url: &str,
    target: &str,
    from_frame: bool,
    nav: &Nav,
) -> Option<u32> {
    let cp = super::nls::ansi(cpu);
    let stored = stored_url(url, cp);
    let who = if from_frame { events::FRAME } else { events::SELF };
    // Inside an event, such as a BeforeNavigate2 whose sink calls
    // Navigate2 with navOpenInNewWindow, NewWindow2 comes before the call
    // returns (`events-win98se-86box.txt`, 1p).
    if events::firing(cpu, slot) {
        return events::run_now(cpu, slot, events::new_window_now(&stored, target, who));
    }
    let plan = events::new_window_plan(&stored, target, who);
    events::insert(cpu, slot, with_click(plan, nav))
}

/// A sink cancelled the BeforeNavigate2 at the front of the list. Of the
/// control's page, the page that is shown stays, as 1n of
/// `events-win98se-86box.txt` shows; of a frame, only that frame stops.
/// The window to draw again, if any.
fn cancel_navigation(cpu: &mut Cpu, slot: usize) -> Option<u32> {
    let cp = super::nls::ansi(cpu);
    let b = browser(cpu, slot)?;
    let front = b.events.front().cloned()?;
    if front.a == events::FRAME {
        return cancel_frame(b, &front.frame, cp);
    }
    let shown = b.saved_html.is_some().then(|| event_url(&b.url, cp));
    let ready = if shown.is_some() { 4 } else { 0 };
    let mut plan = vec![events::state(ready, false)];
    plan.extend(events::cancelled_plan(shown.as_deref()));
    plan.extend(kept_frame_steps(b));
    b.events = plan.into();
    b.pending_page = None;
    b.pending_nav_url.clear();
    b.kept_post = b.pending_post.take();
    None
}

/// The steps of the navigations of frames alone (`FRAME_GO`) in the list
/// after its front, such as one that a sink of the cancelled
/// BeforeNavigate2 started: the control takes them after the cancelled
/// navigation's, from the message loop. Windows wasn't probed for this:
/// in 1p the sink that cancels opens a new window, and in 1q the sink
/// that navigates a frame doesn't cancel.
fn kept_frame_steps(b: &WebBrowser) -> Vec<events::Ev> {
    let alone: HashSet<&str> = b
        .events
        .iter()
        .filter(|e| e.kind == events::FRAME_GO)
        .map(|e| e.frame.as_str())
        .collect();
    let steps: Vec<events::Ev> = b
        .events
        .iter()
        .skip(1)
        .filter(|e| alone.contains(e.frame.as_str()))
        .cloned()
        .collect();
    if steps.is_empty() {
        return steps;
    }
    let mut v = vec![events::Ev {
        kind: events::YIELD,
        ..events::Ev::default()
    }];
    v.extend(steps);
    v
}

/// The page of a frameset in a frame, as one that is never read.
const BLANK_FRAME: &str = "<html><body bgcolor=\"#ffffff\"></body></html>";

/// The frame `frame`'s BeforeNavigate2 was cancelled: the steps of that
/// frame go. A page for it that came with its frameset isn't shown: the
/// frame is left blank. A navigation of the frame alone (`FRAME_GO`)
/// leaves it the page it shows.
fn cancel_frame(b: &mut WebBrowser, frame: &str, cp: super::nls::CodePage) -> Option<u32> {
    b.events.pop_front();
    let mine = |e: &events::Ev| e.frame == frame;
    let alone = b.events.iter().any(|e| mine(e) && e.kind == events::FRAME_GO);
    b.events.retain(|e| !mine(e));
    unmerge_frames(b, cp);
    if alone {
        return None;
    }
    let key = frame.to_string();
    let blank = || html::parse_with_clock(BLANK_FRAME, script::Clock::default(), |_| None);
    let blank_bytes = || (resource_key("frame", &key), BLANK_FRAME.as_bytes().to_vec());
    if let Some(page) = b.pending_page.as_deref_mut()
        && page.frames.docs.contains_key(&key)
    {
        page.frames.docs.insert(key.clone(), blank());
        page.files.retain(|(k, _)| *k != blank_bytes().0);
        page.files.push(blank_bytes());
        return None;
    }
    if !b.frame_docs.contains_key(&key) {
        return None;
    }
    b.frame_docs.insert(key.clone(), blank());
    b.saved_resources.retain(|(k, _)| *k != blank_bytes().0);
    b.saved_resources.push(blank_bytes());
    b.layout = None;
    b.layout_width = 0;
    (b.hwnd != 0).then_some(b.hwnd)
}

/// A frame navigation that a sink of another frame's BeforeNavigate2
/// started shares that frame's status texts and downloads
/// (`events::merge_frames`, 1q). With that frame's steps gone, when its
/// BeforeNavigate2 is cancelled, the control gives it all of its own
/// again, as when it is taken alone. 1q doesn't cancel, so what Windows
/// does then wasn't probed.
fn unmerge_frames(b: &mut WebBrowser, cp: super::nls::CodePage) {
    let goes: Vec<(String, String)> = b
        .events
        .iter()
        .filter(|e| e.kind == events::FRAME_GO)
        .map(|e| (e.frame.clone(), e.text.clone()))
        .collect();
    for (frame, go) in goes {
        let plan = events::frame_plan(&frame, &frame_target(&go, cp), &go);
        let own = |e: &events::Ev| e.frame == frame;
        let left = b.events.iter().filter(|e| own(e)).count();
        // The plan's steps but its YIELD carry the frame. One whose
        // BeforeNavigate2 was sent has begun, and keeps what is left.
        let begun = !b.events.iter().any(|e| own(e) && e.kind == events::BEFORE);
        if begun || left + 1 >= plan.len() {
            continue;
        }
        let Some(at) = b.events.iter().position(own) else {
            continue;
        };
        b.events.retain(|e| !own(e));
        for (i, e) in plan.into_iter().enumerate() {
            b.events.insert(at + i, e);
        }
    }
}

/// The object that the events of the frame `frame`'s page carry: another
/// than the control (`events-win98se-86box.txt`, 1h), the frame's own
/// WebBrowser, as on Windows, one for each frame.
fn frame_disp(cpu: &mut Cpu, slot: usize, frame: &str) -> Option<u32> {
    let key = frame.to_string();
    let b = browser(cpu, slot)?;
    if let Some((_, p)) = b.frame_objs.iter().find(|(k, _)| *k == key) {
        return Some(*p);
    }
    let ptr = com::new_interface(cpu, dll(), V_FRAME, (slot + 1) as u32, 0)?;
    browser(cpu, slot)?.frame_objs.push((key, ptr));
    Some(ptr)
}

/// Take the step `e` of a navigation, one that isn't an event. The window
/// to call InvalidateRect on, or SetFocus for `FOCUS`, if any.
fn act(cpu: &mut Cpu, slot: usize, e: &events::Ev) -> Option<u32> {
    let hwnd = browser(cpu, slot)?.hwnd;
    let window = (hwnd != 0).then_some(hwnd);
    match e.kind {
        events::HISTORY => {
            let b = browser(cpu, slot)?;
            let url = b.pending_nav_url.clone();
            let (push, target, replace) = (
                b.pending_nav_push_history,
                b.pending_nav_history_pos,
                b.pending_nav_replace,
            );
            record_history(b, &url, push, target, replace);
            None
        }
        events::STATE => {
            let b = browser(cpu, slot)?;
            b.ready_state = e.a as u32;
            b.busy = e.b != 0;
            None
        }
        events::COMMIT => {
            commit(cpu, slot);
            window
        }
        events::JUMP => {
            let b = browser(cpu, slot)?;
            b.url = b.pending_nav_url.clone();
            b.pending_post = None;
            let (_, frag) = doc_part(&b.url);
            match frag.filter(|f| !f.is_empty()) {
                Some(f) => b.pending_anchor = Some(f.to_string()),
                None => {
                    b.pending_anchor = None;
                    b.scroll_x = 0;
                    b.scroll_y = 0;
                }
            }
            window
        }
        events::FRAME_GO => {
            let key = e.frame.clone();
            navigate_frame(cpu, slot, &key, &e.text);
            let b = browser(cpu, slot)?;
            b.scroll_x = 0;
            b.scroll_y = 0;
            let (_, frag) = doc_part(&e.text);
            b.pending_anchor = frag.filter(|f| !f.is_empty()).map(String::from);
            window
        }
        events::RELOAD => {
            let url = browser(cpu, slot)?.url.clone();
            let (doc, _) = doc_part(&url);
            let doc = doc.to_string();
            load_document(cpu, slot, &doc);
            window
        }
        events::PENDING => {
            let b = browser(cpu, slot)?;
            b.pending_nav_url = e.text.clone();
            b.pending_page = Some(Box::new(error_page()));
            None
        }
        events::FOCUS => window,
        events::READ => {
            read_rest(cpu, slot, e);
            None
        }
        _ => None,
    }
}

/// Bring `b`'s history in line with its new address `url`: at `target`,
/// where GoBack and GoForward go, in place of the current entry if
/// `replace`, or in an entry after the current one if `push`.
fn record_history(b: &mut WebBrowser, url: &str, push: bool, target: Option<usize>, replace: bool) {
    if let Some(pos) = target {
        if pos < b.history.len() {
            b.history_pos = pos;
        }
        return;
    }
    if replace && !b.history.is_empty() {
        b.history.truncate(b.history_pos + 1);
        b.history[b.history_pos] = url.to_string();
        return;
    }
    if !push {
        return;
    }
    // about:blank as the control's first page is left out of the history
    // when the next page comes: Back stays off then (10b of
    // `fail-win98se-86box.txt`). A navNoHistory navigation takes its
    // place in the entry above, which Windows wasn't probed for.
    if b.history.len() == 1 && b.history[0].eq_ignore_ascii_case(events::BLANK) {
        b.history.clear();
    }
    if !b.history.is_empty() {
        b.history.truncate(b.history_pos + 1);
    }
    if b.history.last().map(String::as_str) != Some(url) {
        b.history.push(url.to_string());
        if b.history.len() > MAX_HISTORY {
            let drop = b.history.len() - MAX_HISTORY;
            b.history.drain(0..drop);
        }
    }
    b.history_pos = b.history.len() - 1;
}

/// Show the page that the navigation under way read, and make its address
/// the control's.
fn commit(cpu: &mut Cpu, slot: usize) {
    let (stored, hwnd, page) = match browser(cpu, slot) {
        Some(b) => (b.pending_nav_url.clone(), b.hwnd, b.pending_page.take()),
        None => return,
    };
    if hwnd != 0 {
        user32::message::kill_timer(cpu, &[hwnd, REFRESH_TIMER_ID]);
    }
    let (doc_url, frag) = doc_part(&stored);
    let doc_url = doc_url.to_string();
    let frag = frag.filter(|f| !f.is_empty()).map(String::from);
    let page = match page {
        Some(page) => *page,
        None => fetch_page(cpu, &doc_url).unwrap_or_else(|()| error_page()),
    };
    install_page(cpu, slot, page);

    let refresh_info = {
        let Some(b) = browser(cpu, slot) else {
            return;
        };
        b.url = stored;
        b.pending_post = None;
        b.pending_anchor = frag;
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

/// A page read with its scripts, pictures and frames, not yet shown.
#[derive(Clone, Debug, Default)]
struct Page {
    raw_html: Vec<u8>,
    base_dir: String,
    code_page: u32,
    clock_ms: i64,
    files: Vec<Resource>,
    doc: html::Document,
    frames: Frames,
    images: HashMap<String, render::DecodedImage>,
}

/// Read the page at `url`: Err for a file that can't be read. A network
/// address gives the error page, but for ftp:, whose folder view
/// (`fail-win98se-86box.txt`, 10e) is a blank page here.
fn fetch_page(cpu: &mut Cpu, url: &str) -> Result<Page, ()> {
    let lower = url.to_ascii_lowercase();
    let default_cp = super::nls::ansi(cpu);
    let blank = url.is_empty() || lower == "about:blank" || lower.starts_with("ftp:");
    let (raw_html, base_dir): (Vec<u8>, String) = if blank {
        (
            b"<html><body bgcolor=\"#ffffff\"></body></html>".to_vec(),
            String::new(),
        )
    } else if is_network(url) || lower.starts_with("res:") {
        (error_page().raw_html, String::new())
    } else {
        let win_path = url_to_win_path(url, default_cp);
        let dir = parent_dir(&win_path);
        let bytes = read_local_file(cpu, &win_path).map_err(|_| ())?;
        (bytes, dir)
    };
    Ok(parse_fetched(cpu, raw_html, base_dir, url))
}

/// The page of `raw_html`, at `url`, with its files read.
fn parse_fetched(cpu: &mut Cpu, raw_html: Vec<u8>, base_dir: String, url: &str) -> Page {
    let default_cp = super::nls::ansi(cpu);
    let clock = emulated_clock(cpu);
    let mut files = Vec::new();
    let doc = read_page(cpu, &raw_html, &base_dir, default_cp, clock, &mut files);
    let mut frames = Frames::default();
    let targets = frames_of(&doc, url, default_cp);
    load_frames(cpu, targets, default_cp, clock, &mut files, &mut frames);
    let images = decode_images(&files);
    Page {
        raw_html,
        base_dir,
        code_page: default_cp.number(),
        clock_ms: clock.epoch_ms,
        files,
        doc,
        frames,
        images,
    }
}

/// Show `page` in the control.
fn install_page(cpu: &mut Cpu, slot: usize, page: Page) {
    // The error page, made without reading anything, is parsed here.
    let page = if page.code_page == 0 {
        parse_fetched(cpu, page.raw_html, page.base_dir, "")
    } else {
        page
    };
    clear_owned_fonts(cpu, slot);
    if let Some(b) = browser(cpu, slot) {
        b.title = page.doc.title.clone();
        b.saved_html = Some(page.raw_html);
        b.saved_base_dir = page.base_dir;
        b.saved_code_page = page.code_page;
        b.saved_clock_ms = page.clock_ms;
        b.saved_resources = page.files;
        b.frame_urls = page.frames.urls;
        b.doc = Some(page.doc);
        b.frame_docs = page.frames.docs;
        b.images = page.images;
        b.layout = None;
        b.layout_width = 0;
    }
}

/// Read the page at `url` again and show it, or the error page.
fn load_document(cpu: &mut Cpu, slot: usize, url: &str) {
    if url.to_ascii_lowercase().starts_with("javascript:") {
        return;
    }
    let page = fetch_page(cpu, url).unwrap_or_else(|()| error_page());
    install_page(cpu, slot, page);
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
#[derive(Clone, Debug, Default)]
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
    let key = dest_key.to_string();
    // After a save state loads, the pages are parsed only when the control
    // paints: without them every other frame would look unshown, and go.
    let need_doc = browser(cpu, slot).is_some_and(|b| b.doc.is_none() && b.saved_html.is_some());
    if need_doc {
        rebuild_from_saved(cpu, slot);
    }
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
    let ansi = super::nls::ansi(cpu);
    let Some((doc, frame_docs, images)) = browser(cpu, slot).and_then(|b| {
        let cp = super::nls::CodePage::by_number(b.saved_code_page).unwrap_or(ansi);
        let (doc, frame_docs) = parse_saved(b, cp)?;
        Some((doc, frame_docs, decode_images(&b.saved_resources)))
    }) else {
        return;
    };

    clear_owned_fonts(cpu, slot);

    if let Some(b) = browser(cpu, slot) {
        b.doc = Some(doc);
        b.frame_docs = frame_docs;
        b.images = images;
        b.layout = None;
        b.layout_width = 0;
    }
}

/// The page and the frames' pages that `b`'s saved bytes hold, parsed in
/// the code page `cp`, or None without a page.
fn parse_saved(
    b: &WebBrowser,
    cp: super::nls::CodePage,
) -> Option<(html::Document, HashMap<String, html::Document>)> {
    let raw_html = b.saved_html.as_ref()?;
    let clock = clock_from_epoch_ms(b.saved_clock_ms);
    let kept = |key: &str| -> Option<Vec<u8>> {
        let (_, bytes) = b.saved_resources.iter().find(|(k, _)| k == key)?;
        Some(bytes.clone())
    };
    let script = |path: &str| kept(&resource_key("script", path));
    let doc = parse_page(raw_html, &b.saved_base_dir, cp, clock, script);
    let mut frame_docs = HashMap::new();
    for (key, url) in &b.frame_urls {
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
    Some((doc, frame_docs))
}

/// After a save state loads: the frame keys of a state saved before frames
/// kept their names' letters (`frame_key_of`), which had a frame's name in
/// small letters, or the `src` alone of a frame with no name, become the
/// keys that its saved pages give now. Such a state is told by its keys: a
/// later one keeps only keys that its pages give, and an old one has a key
/// that they don't give, but whose old form one of them has.
pub(super) fn after_load(state: &mut State) {
    for b in state.browsers.iter_mut().flatten() {
        rekey_frames(b);
    }
}

fn rekey_frames(b: &mut WebBrowser) {
    if b.frame_urls.is_empty() {
        return;
    }
    let cp =
        super::nls::CodePage::by_number(b.saved_code_page).unwrap_or(super::nls::CodePage::WESTERN);
    let Some((doc, docs)) = parse_saved(b, cp) else {
        return;
    };
    let keys: Vec<String> = b.frame_urls.iter().map(|(k, _)| k.clone()).collect();
    let mut renames: Vec<(String, String)> = Vec::new();
    let mut seen = HashSet::new();
    let mut pages = vec![&doc];
    while let Some(page) = pages.pop() {
        for (key, _) in frame_srcs(page) {
            let old = key.strip_prefix(UNNAMED).unwrap_or(&key);
            let saved = if keys.contains(&key) {
                Some(key.clone())
            } else {
                keys.iter().find(|k| k.eq_ignore_ascii_case(old)).cloned()
            };
            let Some(saved) = saved.filter(|k| seen.insert(k.clone())) else {
                continue;
            };
            if saved != key {
                renames.push((saved.clone(), key));
            }
            pages.extend(docs.get(&saved));
        }
    }
    for (old, new) in renames {
        let urls = b.frame_urls.iter_mut().map(|(k, _)| k);
        for k in urls.chain(b.frame_objs.iter_mut().map(|(k, _)| k)) {
            if *k == old {
                *k = new.clone();
            }
        }
        for kind in ["frame", "clock"] {
            let (from, to) = (resource_key(kind, &old), resource_key(kind, &new));
            for (k, _) in &mut b.saved_resources {
                if *k == from {
                    *k = to.clone();
                }
            }
        }
        // Earlier versions matched an event's frame without case.
        for e in &mut b.events {
            if !e.frame.is_empty() && e.frame.eq_ignore_ascii_case(&old) {
                e.frame = new.clone();
            }
        }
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

/// What the key of a frame with no name starts with: its `src` follows.
/// No frame's name can start with it.
const UNNAMED: char = '\u{1}';

/// A frame's key: its name as the page writes it, which a target matches
/// letter for letter (`events-win98se-86box.txt`, 1o: "main" and "MAIN"
/// open new windows beside a frame "Main"), or for a frame with no name
/// `UNNAMED` and its `src`.
fn frame_key_of(el: &html::Element) -> Option<String> {
    if let Some(name) = el.attr("name")
        && !name.is_empty()
    {
        return Some(name.to_string());
    }
    el.attr("src")
        .filter(|s| !s.is_empty())
        .map(|src| format!("{UNNAMED}{src}"))
}

/// The TargetFrameName that the events of the frame `key` carry: its name,
/// or none for a frame without one (1o).
pub(super) fn frame_name(key: &str) -> &str {
    if key.starts_with(UNNAMED) { "" } else { key }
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
        || lower.starts_with("res:")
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

/// Format a stored URL or Windows local path as Windows 98 SE's
/// `LocationURL` gives it: `file:///C:/...`, each character in the system
/// ANSI code page `cp`, with bytes from 0xA0 up written as `%XX` and a
/// character whose byte is 0x80 to 0x9F (such as the euro sign in 1252)
/// kept as it is, a space as `%20` and the fragment kept, a bare `#`
/// too (`fail-win98se-86box.txt`, 9a to 9f).
pub(crate) fn format_location_url(url: &str, cp: super::nls::CodePage) -> String {
    if url.is_empty() {
        return String::new();
    }
    if !is_local_path(url) {
        return url.to_string();
    }
    let (path_part, frag) = doc_part(url);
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
            let bytes = cp.encode(units);
            if bytes.iter().any(|b| (0x80..0xA0).contains(b)) {
                out.push(ch);
            } else {
                for b in bytes {
                    out.push_str(&format!("%{b:02X}"));
                }
            }
        } else {
            out.push(ch);
        }
    }
    if let Some(f) = frag {
        out.push('#');
        out.push_str(f);
    }
    out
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

/// `s` with its `%XX` escapes replaced by the characters they stand for
/// in the system ANSI code page `cp`, in which `format_location_url`
/// writes them. Windows 98 SE reads them so: no run of escapes is UTF-8
/// there (`fail-win98se-86box.txt`, 9g and 9h).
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
        out.push_str(&String::from_utf16_lossy(&cp.decode(&run)));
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
        events::WM_EVENTS => {
            let slot = browser_by_hwnd(cpu, hwnd)?;
            let waiting = browser(cpu, slot)
                .is_some_and(|b| !b.events.is_empty() && b.firing_gen != b.event_gen);
            if waiting {
                return events::run(cpu, slot);
            }
            Some(0)
        }
        WM_DESTROY => {
            user32::message::kill_timer(cpu, &[hwnd, REFRESH_TIMER_ID]);
            user32::message::kill_timer(cpu, &[hwnd, events::EVENTS_TIMER_ID]);
            if let Some(slot) = browser_by_hwnd(cpu, hwnd)
                && let Some(b) = browser(cpu, slot)
            {
                b.hwnd = 0;
            }
            Some(0)
        }
        WM_TIMER if wp == events::EVENTS_TIMER_ID => {
            user32::message::kill_timer(cpu, &[hwnd, events::EVENTS_TIMER_ID]);
            let slot = browser_by_hwnd(cpu, hwnd)?;
            let waiting = browser(cpu, slot)
                .is_some_and(|b| !b.events.is_empty() && b.firing_gen != b.event_gen);
            if waiting {
                return events::run(cpu, slot);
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
                return click_link(cpu, slot, hwnd, &href, &target, &source_frame);
            }
            // Focus the browser child window so arrow/PageUp/PageDown keys work.
            task::start(cpu, task::SHDOCVW, vec![K_MOVE, hwnd, SW_SHOW, 2], 0)
        }
        _ => defwnd::def_window_proc(cpu, args),
    }
}

/// A click on the link to `href` with the target `target`, in the frame
/// `source_frame` or in the page itself (empty).
fn click_link(
    cpu: &mut Cpu,
    slot: usize,
    hwnd: u32,
    href: &str,
    target: &str,
    source_frame: &str,
) -> Option<u32> {
    let cp = super::nls::ansi(cpu);
    let (url, frames): (String, HashSet<String>) = browser(cpu, slot)
        .map(|b| (b.url.clone(), b.frame_urls.iter().map(|(k, _)| k.clone()).collect()))
        .unwrap_or_default();
    let frame_base = if source_frame.is_empty() {
        url.clone()
    } else {
        browser(cpu, slot)
            .and_then(|b| {
                b.frame_urls
                    .iter()
                    .find(|(k, _)| k == source_frame)
                    .map(|(_, u)| u.clone())
            })
            .unwrap_or_else(|| url.clone())
    };
    let resolved = resolve_url(&frame_base, href, cp);
    if resolved.to_ascii_lowercase().starts_with("javascript:") {
        return task::start(cpu, task::SHDOCVW, vec![K_MOVE, hwnd, SW_SHOW, 2], 0);
    }
    let nav = Nav {
        push: true,
        focus: true,
        hover: Some(format_location_url(&stored_url(&resolved, cp), cp)),
        ..Nav::default()
    };
    let t_lower = target.trim().to_ascii_lowercase();
    // A link in a frame that opens a window is the frame's: its
    // DWebBrowserEvents event is FrameNewWindow (7e).
    let from_frame = !source_frame.is_empty();
    let dest_key = match t_lower.as_str() {
        "" | "_self" => source_frame.to_string(),
        "_top" | "_parent" => String::new(),
        "_blank" => String::new(),
        _ => target.trim().to_string(),
    };
    if dest_key.is_empty() {
        if t_lower == "_blank" {
            return navigate_new_window(cpu, slot, &resolved, "", from_frame, &nav);
        }
        return navigate(cpu, slot, &resolved, nav);
    }
    if !frames.contains(&dest_key) {
        // A target that names no frame opens a new window
        // (`click-win98se-86box.txt`, 7c).
        return navigate_new_window(cpu, slot, &resolved, target.trim(), from_frame, &nav);
    }
    let (new_doc, new_frag) = split_fragment(&resolved);
    let (cur_doc, _) = split_fragment(&frame_base);
    let jump =
        dest_key == source_frame && resolved.contains('#') && new_doc.eq_ignore_ascii_case(cur_doc);
    if !jump {
        let name = if matches!(t_lower.as_str(), "" | "_self") {
            source_frame
        } else {
            target.trim()
        };
        return navigate_in_frame(cpu, slot, name, &resolved, &nav);
    }
    if let Some(b) = browser(cpu, slot) {
        // A jump to `#` goes to the top.
        if new_frag.is_none() {
            b.scroll_x = 0;
            b.scroll_y = 0;
        }
        b.pending_anchor = new_frag.map(String::from);
    }
    ensure_layout(cpu, slot, hwnd);
    task::start(
        cpu,
        task::SHDOCVW,
        vec![K_SCROLL_UPDATE, slot as u32, hwnd, 1, 1],
        128,
    )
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
        K_EVENTS => events::step(cpu, t),
        K_ONESHOT => events::oneshot_step(cpu, t),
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
            // A navigation whose next steps waited for a message or a
            // timer of a window that has gone since goes on from the
            // message loop of this one.
            if browser(cpu, slot).is_some_and(|b| !b.events.is_empty() && b.firing_gen != b.event_gen) {
                user32::message::post_message(cpu, &[hwnd, events::WM_EVENTS, 0, 0]);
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
        // Windows 98 SE reads a UTF-8 run as the code page's bytes too
        // (`fail-win98se-86box.txt`, 9g: `%C3%A9` names `\u{c3}\u{a9}`).
        assert_eq!(
            url_to_win_path("file:///C:/Gru%C3%9F.htm", CodePage::WESTERN),
            "C:\\Gru\u{c3}\u{178}.htm"
        );
    }

    /// LocationURL escapes as 9a to 9f of `fail-win98se-86box.txt` show:
    /// a byte from 0xA0 up as `%XX`, a character whose byte is 0x80 to
    /// 0x9F as it is, a space as `%20`, and a fragment kept, a bare `#`
    /// too (`events-win98se-86box.txt`, 6c).
    #[test]
    fn location_url_escapes_as_windows_does() {
        use crate::win32::nls::CodePage;
        let cp = CodePage::WESTERN;
        for (path, url) in [
            ("C:\\WBFAIL\\a b.htm", "file:///C:/WBFAIL/a%20b.htm"),
            ("C:\\WBFAIL\\\u{20ac}.htm", "file:///C:/WBFAIL/\u{20ac}.htm"),
            ("C:\\WBFAIL\\\u{152}.htm", "file:///C:/WBFAIL/\u{152}.htm"),
            ("C:\\WBFAIL\\\u{178}.htm", "file:///C:/WBFAIL/\u{178}.htm"),
            ("C:\\WBFAIL\\\u{e9}.htm", "file:///C:/WBFAIL/%E9.htm"),
            ("C:\\WBFAIL\\x.htm#frag", "file:///C:/WBFAIL/x.htm#frag"),
            ("C:\\WBEV\\long.htm#", "file:///C:/WBEV/long.htm#"),
        ] {
            assert_eq!(format_location_url(path, cp), url, "{path}");
        }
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
            [("Menu", "menu.htm"), ("main", ""), ("low", "about:blank")]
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

    /// Post data goes on to the next navigation only after a
    /// BeforeNavigate2 was cancelled (1n, then 6a, of
    /// `events-win98se-86box.txt`): a navigation that another one takes
    /// the place of doesn't hand its own on, nor does a jump in the page.
    #[test]
    fn post_data_outlives_only_a_cancelled_navigation() {
        let post = Some(b"a=1".to_vec());
        let mut b = WebBrowser::default();
        b.pending_post = post_for(&mut b, post.clone());
        assert_eq!(b.pending_post, post);
        // Another navigation, before the first was shown or cancelled.
        b.pending_post = post_for(&mut b, None);
        assert_eq!(b.pending_post, None, "the replaced one's post data");
        // Cancelled: the next one sends it, and the one after doesn't.
        b.pending_post = post_for(&mut b, post.clone());
        b.kept_post = b.pending_post.take();
        b.pending_post = post_for(&mut b, None);
        assert_eq!(b.pending_post, post, "after a cancel");
        b.pending_post = post_for(&mut b, None);
        assert_eq!(b.pending_post, None, "twice after a cancel");
    }

    /// Cancelling a frame's BeforeNavigate2 drops that frame's steps,
    /// and leaves it blank in the frameset that is read; the frameset's
    /// own steps and the other frame's stay.
    #[test]
    fn a_cancelled_frame_drops_its_steps_alone() {
        let page = |source: &str| html::parse(source, |_| None);
        let target = events::Target {
            event_url: "C:\\index.htm".into(),
            status_url: "file://C:\\index.htm".into(),
            name: "index".into(),
            title: "Frameset".into(),
            frames: vec![
                ("left".into(), "C:\\l.htm".into()),
                ("right".into(), "C:\\r.htm".into()),
            ],
        };
        let plan = events::load_plan(&target, false);
        let at = plan
            .iter()
            .position(|e| e.kind == events::BEFORE && e.frame == "left")
            .unwrap();
        let mut b = WebBrowser {
            events: plan[at..].to_vec().into(),
            pending_page: Some(Box::new(Page {
                frames: Frames {
                    docs: HashMap::from([
                        ("left".to_string(), page("<body>L</body>")),
                        ("right".to_string(), page("<body>R</body>")),
                    ]),
                    urls: Vec::new(),
                },
                ..Page::default()
            })),
            ..WebBrowser::default()
        };
        let before = b.events.len();
        let cp = super::super::nls::CodePage::WESTERN;
        assert_eq!(cancel_frame(&mut b, "left", cp), None);
        assert!(b.events.iter().all(|e| e.frame != "left"), "{:?}", b.events);
        // The BeforeNavigate2, NavigateComplete2 and DocumentComplete.
        assert_eq!(before - b.events.len(), 3);
        let selves = b.events.iter().filter(|e| e.a == events::SELF);
        assert!(selves.filter(|e| e.kind == events::DOC_DONE).count() == 1);
        assert!(b.events.iter().any(|e| e.frame == "right"));
        let docs = &b.pending_page.as_ref().unwrap().frames.docs;
        let text = |key: &str| format!("{:?}", docs[key].nodes);
        assert!(!text("left").contains("Text(\"L\")"), "{}", text("left"));
        assert!(text("right").contains("Text(\"R\")"), "{}", text("right"));
    }

    /// Every member of IWebBrowser2 has its dispid, which names it back,
    /// for a frame's Invoke.
    #[test]
    fn every_member_has_a_dispid() {
        for name in MEMBERS {
            let id = wb_dispid_by_name(name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(wb_dispid_by_name_of(id), Some(name));
        }
        assert_eq!(wb_dispid_by_name_of(-525), Some("ReadyState"));
        assert_eq!(wb_dispid_by_name_of(9999), None);
    }

    /// A control made in the place of a released one takes list numbers
    /// that none of the old one's lists had, so that a task left from
    /// one of those doesn't send the new control's events.
    #[test]
    fn a_new_control_takes_new_list_numbers() {
        let mut st = State::default();
        st.browsers.push(Some(WebBrowser::default()));
        st.renumber(0);
        let old = st.browsers[0].as_ref().unwrap().event_gen;
        st.browsers[0] = Some(WebBrowser::default());
        st.renumber(0);
        let new = st.browsers[0].as_ref().unwrap().event_gen;
        assert_ne!(new, 0);
        assert_ne!(new, old);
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
            record_history(&mut b, url, true, None, false);
        }
        assert_eq!((b.history.len(), b.history_pos), (3, 2));
        record_history(&mut b, "", false, Some(1), false);
        assert_eq!(b.history_pos, 1);
        // A new page takes the place of what GoForward would go to.
        record_history(&mut b, "C:\\b.htm", true, None, false);
        assert_eq!(b.history, ["C:\\p.htm", "C:\\a.htm", "C:\\b.htm"]);
        assert_eq!(b.history_pos, 2);
        // navNoHistory: the next page takes the current one's place
        // (`events-win98se-86box.txt`, 1d: GoBack from C goes to B).
        record_history(&mut b, "C:\\c.htm", true, None, true);
        assert_eq!(b.history, ["C:\\p.htm", "C:\\a.htm", "C:\\c.htm"]);
        assert_eq!(b.history_pos, 2);
    }

    /// 1o of `events-win98se-86box.txt`: a frame's key is its name as the
    /// page writes it, and a frame with no name has a key that no target
    /// can name, and no name in its events.
    #[test]
    fn frames_keep_their_names_as_written() {
        let src = "<frameset cols=\"50%,*\"><frame name=\"Main\" src=\"l.htm\">\
                   <frame src=\"r.htm\"></frameset>";
        let doc = html::parse(src, |_| None);
        let keys: Vec<String> = frame_srcs(&doc).into_iter().map(|(k, _)| k).collect();
        assert_eq!(keys[0], "Main");
        assert_ne!(keys[1], "r.htm");
        assert_eq!(frame_name(&keys[0]), "Main");
        assert_eq!(frame_name(&keys[1]), "");
        let b = WebBrowser {
            frame_urls: vec![("Main".into(), "C:\\l.htm".into())],
            ..WebBrowser::default()
        };
        assert!(has_frame(&b, "Main"));
        assert!(!has_frame(&b, "main"));
        assert!(!has_frame(&b, "MAIN"));
    }

    /// A sink that cancels the control's BeforeNavigate2 and navigates a
    /// frame in it: the frame's steps stay after the cancelled ones.
    #[test]
    fn a_cancel_keeps_the_frame_steps_a_sink_started() {
        let t = events::Target {
            event_url: "C:\\p.htm".into(),
            status_url: "file://C:\\p.htm".into(),
            ..events::Target::default()
        };
        let own = events::load_plan(&t, false);
        let at = own.iter().position(|e| e.kind == events::BEFORE).unwrap();
        let frame = events::frame_plan("right", &t, "C:\\p.htm");
        let mut list: Vec<events::Ev> = own[at..=at].to_vec();
        list.extend(frame.iter().cloned());
        list.extend(own[at + 1..].iter().cloned());
        let b = WebBrowser {
            events: list.into(),
            ..WebBrowser::default()
        };
        let kept = kept_frame_steps(&b);
        assert_eq!(kept[0].kind, events::YIELD);
        let frames: Vec<_> = frame.into_iter().filter(|e| e.kind != events::YIELD).collect();
        assert_eq!(kept[1..], frames[..]);
    }

    /// 10b of `fail-win98se-86box.txt`: about:blank as the first page is
    /// left out of the history when the next one comes, so Back stays
    /// off; a page left for about:blank stays in it.
    #[test]
    fn a_first_about_blank_is_not_kept_in_the_history() {
        let mut b = WebBrowser::default();
        record_history(&mut b, "about:blank", true, None, false);
        record_history(&mut b, "C:\\plain.htm", true, None, false);
        assert_eq!(b.history, ["C:\\plain.htm"]);
        assert_eq!(events::can_go(&b), (false, false));
        record_history(&mut b, "about:blank", true, None, false);
        assert_eq!(b.history, ["C:\\plain.htm", "about:blank"]);
        assert_eq!(events::can_go(&b), (true, false));
    }

    /// 8d: a bare host gets "/". Forms that weren't probed stay as they
    /// are: a backslash isn't taken for the start of a path, so
    /// `http://host\page.htm` doesn't get a "/" at its end.
    #[test]
    fn only_a_bare_host_gets_a_slash() {
        assert_eq!(with_root_path("http://www.msn.com"), "http://www.msn.com/");
        for url in [
            "http://host\\page.htm",
            "http://host/page.htm",
            "http://host?q=1",
            "http://host#top",
            "http://",
            "file:///C:/a.htm",
        ] {
            assert_eq!(with_root_path(url), url);
        }
    }

    /// 8f and 8g of `fail-win98se-86box.txt`: GoHome and GoSearch go to
    /// the user's start and search pages, a fresh Windows 98 SE's at
    /// first, and to the machine's once the user's are deleted.
    #[test]
    fn home_and_search_pages_come_from_the_registry() {
        let dir = crate::test_dir::path("shdocvw-ie-pages");
        std::fs::create_dir_all(&dir).unwrap();
        let mut cpu = Cpu::new(dir);
        cpu.bus.win32.os = super::super::version::WindowsVersion::Win98Se;
        let home = |cpu: &mut Cpu| ie_page(cpu, "Start Page", HOME_FALLBACK);
        let search = |cpu: &mut Cpu| ie_page(cpu, "Search Page", SEARCH_FALLBACK);
        assert_eq!(home(&mut cpu), "http://www.msn.com");
        assert_eq!(search(&mut cpu), SEARCH_FALLBACK);
        let user = super::super::registry::HKEY_CURRENT_USER;
        let page = "file:///C:/home.htm";
        super::super::registry::set_string_now(&mut cpu, user, IE_MAIN, "Start Page", page);
        assert_eq!(home(&mut cpu), page);
        for name in ["Start Page", "Search Page"] {
            super::super::registry::delete_value_now(&mut cpu, user, IE_MAIN, name);
        }
        assert_eq!(home(&mut cpu), HOME_FALLBACK);
        assert_eq!(search(&mut cpu), SEARCH_FALLBACK);
    }

    /// 8g of `fail-win98se-86box.txt`: without the user's values, GoHome
    /// and GoSearch go to the machine's, whose start page is a template
    /// with the locale's id in it. What a machine's page that differs
    /// from the fresh one, or another locale, gives isn't probed: these
    /// check that the control reads the machine's value and fills it.
    #[test]
    fn without_the_users_pages_the_machines_are_used() {
        let dir = crate::test_dir::path("shdocvw-ie-machine-pages");
        std::fs::create_dir_all(&dir).unwrap();
        let mut cpu = Cpu::new(dir);
        cpu.bus.win32.os = super::super::version::WindowsVersion::Win98Se;
        let (user, machine) = (
            super::super::registry::HKEY_CURRENT_USER,
            super::super::registry::HKEY_LOCAL_MACHINE,
        );
        for name in ["Start Page", "Search Page"] {
            super::super::registry::delete_value_now(&mut cpu, user, IE_MAIN, name);
        }
        // A fresh machine's, filled in: 8g's addresses.
        assert_eq!(ie_page(&mut cpu, "Start Page", ""), HOME_FALLBACK);
        assert_eq!(ie_page(&mut cpu, "Search Page", ""), SEARCH_FALLBACK);
        let set = |cpu: &mut Cpu, name: &str, page: &str| {
            super::super::registry::set_string_now(cpu, machine, IE_MAIN, name, page);
        };
        set(&mut cpu, "Start Page", "http://h/?c={SUB_CLSID}&p={SUB_PRD}&v={SUB_PVER}");
        set(&mut cpu, "Search Page", "file:///C:/find.htm");
        let home = ie_page(&mut cpu, "Start Page", HOME_FALLBACK);
        assert_eq!(home, "http://h/?c=0x0409&p=ie&v=5.0");
        let search = ie_page(&mut cpu, "Search Page", SEARCH_FALLBACK);
        assert_eq!(search, "file:///C:/find.htm");
    }

    /// A sink of the left frame's BeforeNavigate2 navigates the right
    /// frame, whose steps go along with the left's (1q), and cancels the
    /// left one, which 1q doesn't. The control then gives the right frame
    /// all of its own steps, its Done and DownloadComplete among them, as
    /// when it is taken alone; Windows wasn't probed for the cancel.
    #[test]
    fn a_frame_merged_with_a_cancelled_one_gets_its_own_steps() {
        let cp = super::super::nls::CodePage::WESTERN;
        let (l, r) = ("C:\\l2.htm", "C:\\r2.htm");
        let left = events::frame_plan("left", &frame_target(l, cp), l);
        let right = events::frame_plan("right", &frame_target(r, cp), r);
        let merged = events::merge_frames(&left[2..], &right).unwrap();
        let mut list = vec![left[1].clone()];
        list.extend(merged);
        let merged_list = list.clone();
        let mut b = WebBrowser {
            events: list.into(),
            ..WebBrowser::default()
        };
        assert_eq!(cancel_frame(&mut b, "left", cp), None);
        let got: Vec<events::Ev> = b.events.into_iter().collect();
        assert_eq!(got, right);
        // The right frame's own sink cancels instead, once the left's
        // first steps are sent: the left frame keeps all that it has left.
        let mut list = merged_list.clone();
        let at = list.iter().position(|e| e.frame == "right").unwrap();
        let left_rest: Vec<events::Ev> = list[at + 1..]
            .iter()
            .filter(|e| e.frame == "left")
            .cloned()
            .collect();
        list.drain(..at);
        let mut b = WebBrowser {
            events: list.into(),
            ..WebBrowser::default()
        };
        assert_eq!(cancel_frame(&mut b, "right", cp), None);
        let got: Vec<events::Ev> = b.events.into_iter().collect();
        assert_eq!(got, left_rest);
    }

    /// 10e: an ftp: address shows a blank page, which COMMIT reads when the
    /// navigation has none read, as after a save state loads between
    /// Navigate and COMMIT: not the error page of other network addresses.
    #[test]
    fn an_ftp_page_is_blank_without_a_page_read_before() {
        let dir = crate::test_dir::path("shdocvw-ftp-commit");
        std::fs::create_dir_all(&dir).unwrap();
        let mut cpu = Cpu::new(dir);
        cpu.bus.win32.processes.push(Default::default());
        let b = WebBrowser {
            pending_nav_url: "ftp://ftp.example.com/".into(),
            ..WebBrowser::default()
        };
        state(&mut cpu).browsers.push(Some(b));
        commit(&mut cpu, 0);
        let b = browser(&mut cpu, 0).unwrap();
        let blank = b"<html><body bgcolor=\"#ffffff\"></body></html>";
        assert_eq!(b.saved_html.as_deref(), Some(&blank[..]));
        assert_eq!(b.url, "ftp://ftp.example.com/");
    }

    /// A save state from before frames kept their names' letters keyed the
    /// frame "Main" as "main", and one with no name by its `src` alone.
    /// Once it loads, the keys are the page's: Navigate(url, "Main") finds
    /// the frame, and "main" doesn't (1o). A later state keeps its keys.
    #[test]
    fn an_older_states_frame_keys_become_the_pages() {
        let index = "<frameset cols=\"50%,*\"><frame name=\"Main\" src=\"l.htm\">\
                     <frame src=\"R.htm\"></frameset>";
        let unnamed = format!("{UNNAMED}R.htm");
        let browser_with = |keys: [&str; 2], event: &str| WebBrowser {
            saved_html: Some(index.as_bytes().to_vec()),
            saved_code_page: 1252,
            frame_urls: vec![
                (keys[0].into(), "C:\\l.htm".into()),
                (keys[1].into(), "C:\\R.htm".into()),
            ],
            saved_resources: vec![
                (resource_key("frame", keys[0]), b"<body>L</body>".to_vec()),
                (resource_key("frame", keys[1]), b"<body>R</body>".to_vec()),
            ],
            frame_objs: vec![(keys[0].into(), 0x1234)],
            events: vec![events::Ev {
                kind: events::FRAME_GO,
                frame: event.into(),
                ..events::Ev::default()
            }]
            .into(),
            ..WebBrowser::default()
        };
        let new = browser_with(["Main", &unnamed], "Main");
        let mut s = State {
            browsers: vec![
                Some(browser_with(["main", "r.htm"], "MAIN")),
                Some(new.clone()),
            ],
            ..State::default()
        };
        after_load(&mut s);
        for b in s.browsers.iter().flatten() {
            assert_eq!(b.frame_urls, new.frame_urls);
            assert_eq!(b.saved_resources, new.saved_resources);
            assert_eq!(b.frame_objs, new.frame_objs);
            assert_eq!(b.events, new.events);
            assert!(has_frame(b, "Main") && !has_frame(b, "main"));
        }
    }
}
