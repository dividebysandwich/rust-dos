//! DirectPlay 8's NAT helpers, DPNHPAST.DLL and DPNHUPNP.DLL, whose
//! files directx_files.rs makes: what their five functions do, which the
//! files' code passes on to DPNET's (`entries`) with the helper's number
//! first, and their object, IDirectPlayNATHelp, on a machine whose
//! network finds no NAT server, as the built-in WinSock's (wsock32.rs)
//! never does. Each does what the real one does on Windows 98 SE with
//! DirectX 9.0c in 86Box, with no network card
//! (fixtures/probe-dpnh-win98); the two helpers do the same but for
//! their names and registry keys.
//!
//! - DllRegisterServer writes the helper's class under HKCR\CLSID, its
//!   two ProgIDs and its key under HKLM\Software\Microsoft\
//!   DirectPlayNATHelp, and returns S_OK, also when they are there.
//!   DllUnregisterServer deletes all but the last key, which it leaves
//!   empty, and returns S_OK; E_FAIL when the class's key isn't there.
//! - DllCanUnloadNow returns S_OK, also while a class factory or an
//!   object is alive.
//! - DllGetClassObject gives OLE32's class factory of the helper's own
//!   class (`ole32::new_factory`), for IClassFactory and IUnknown; for
//!   another interface E_NOINTERFACE, and for another class, the other
//!   helper's included, CLASS_E_CLASSNOTAVAILABLE, with NULL stored.
//!   The factory's CreateInstance makes the object.
//! - DirectPlayNATHelpCreate makes the object for IUnknown and the two
//!   interfaces whose IIDs the real DLLs hold,
//!   {154940B6-2278-4A2F-9101-9BA9F431F603} and {154940B7-...}, and
//!   returns E_NOINTERFACE with NULL stored for any other.
//! - Both fault on a NULL GUID or out pointer, as the real ones do.
//!
//! The registry gives the helpers to COM by their files, as Windows does
//! (`is_nat_class`), so CoCreateInstance of a helper's class loads its
//! file and calls its DllGetClassObject; with the class unregistered it
//! fails, as on Windows.

use super::{Class, DPN_OK, object, object_of};
use crate::cpu::Cpu;
use crate::win32::com::{self, CLASS_E_CLASSNOTAVAILABLE, E_INVALIDARG, E_NOINTERFACE, Guid};
use crate::win32::registry::{
    self, HKEY_CLASSES_ROOT, HKEY_LOCAL_MACHINE, Open, REG_DWORD, REG_SZ, Registry,
};

/// One of the two helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Helper {
    Past = 0,
    Upnp = 1,
}

impl Helper {
    pub const ALL: [Helper; 2] = [Helper::Past, Helper::Upnp];

    pub fn of(index: u32) -> Option<Helper> {
        Helper::ALL.into_iter().find(|&h| h as u32 == index)
    }

    /// Its file's name, as InProcServer32 gives it.
    pub fn file(self) -> &'static str {
        match self {
            Helper::Past => "dpnhpast.dll",
            Helper::Upnp => "dpnhupnp.dll",
        }
    }

    pub fn clsid(self) -> Guid {
        match self {
            Helper::Past => CLSID_PAST,
            Helper::Upnp => CLSID_UPNP,
        }
    }

    /// Its class's name, the ProgID without its version, its key under
    /// DirectPlayNATHelp, its DirectPlay8Priority and DirectPlay8InitFlags,
    /// and the subkeys of that key.
    fn names(
        self,
    ) -> (
        &'static str,
        &'static str,
        &'static str,
        u32,
        u32,
        &'static [&'static str],
    ) {
        match self {
            Helper::Past => (
                "DirectPlay NAT Helper PAST Object",
                "DirectPlayNATHelperPAST",
                "DPNHPAST",
                2,
                2,
                &[],
            ),
            Helper::Upnp => (
                "DirectPlay NAT Helper UPnP Object",
                "DirectPlayNATHelperUPnP",
                "DPNHUPnP",
                1,
                0,
                &["ActiveFirewallMappings", "ActiveNATMappings"],
            ),
        }
    }
}

pub const CLSID_PAST: Guid = Guid::new(
    0x963A_B779,
    0x16A1,
    0x477C,
    [0xA3, 0x6D, 0xCB, 0x5E, 0x71, 0x19, 0x38, 0xF7],
);
pub const CLSID_UPNP: Guid = Guid::new(
    0xB9C2_E9C4,
    0x68C1,
    0x4D42,
    [0xA7, 0xA1, 0xE7, 0x6A, 0x26, 0x98, 0x2A, 0xD6],
);

/// What the functions return when the registry has no root key, and
/// DllUnregisterServer of a helper that isn't registered.
const E_UNEXPECTED: u32 = 0x8000_FFFF;
const E_FAIL: u32 = 0x8000_4005;

/// The key the helpers' keys are under, in HKEY_LOCAL_MACHINE.
pub const NAT_HELP: &str = "Software\\Microsoft\\DirectPlayNATHelp";

fn sz(text: &str) -> Vec<u8> {
    let mut data = text.as_bytes().to_vec();
    data.push(0);
    data
}

fn root(registry: &mut Registry, hkey: u32) -> Option<u32> {
    match registry.open(hkey, 0) {
        Open::Key(key) => Some(key),
        _ => None,
    }
}

/// DllRegisterServer: the helper's class and its DirectPlayNATHelp key.
pub fn register(cpu: &mut Cpu, helper: Helper) -> u32 {
    let (name, progid, key_name, priority, flags, subkeys) = helper.names();
    let clsid = helper.clsid().to_string();
    let registry = registry::get(cpu);
    let (Some(classes), Some(machine)) = (
        root(registry, HKEY_CLASSES_ROOT),
        root(registry, HKEY_LOCAL_MACHINE),
    ) else {
        return E_UNEXPECTED;
    };
    let (class, _) = registry.create(classes, &format!("CLSID\\{clsid}"));
    registry.set_value(class, "", REG_SZ, sz(name));
    let (server, _) = registry.create(class, "InProcServer32");
    registry.set_value(server, "", REG_SZ, sz(helper.file()));
    registry.set_value(server, "ThreadingModel", REG_SZ, sz("Both"));
    let (key, _) = registry.create(class, "VersionIndependentProgID");
    registry.set_value(key, "", REG_SZ, sz(progid));
    let (key, _) = registry.create(class, "ProgID");
    registry.set_value(key, "", REG_SZ, sz(&format!("{progid}.1")));
    // The ProgIDs: the current one names the class and the versioned one.
    let (key, _) = registry.create(classes, progid);
    registry.set_value(key, "", REG_SZ, sz(name));
    let (sub, _) = registry.create(key, "CLSID");
    registry.set_value(sub, "", REG_SZ, sz(&clsid));
    let (sub, _) = registry.create(key, "CurVer");
    registry.set_value(sub, "", REG_SZ, sz(&format!("{progid}.1")));
    let (key, _) = registry.create(classes, &format!("{progid}.1"));
    registry.set_value(key, "", REG_SZ, sz(name));
    let (sub, _) = registry.create(key, "CLSID");
    registry.set_value(sub, "", REG_SZ, sz(&clsid));
    let (key, _) = registry.create(machine, &format!("{NAT_HELP}\\{key_name}"));
    registry.set_value(key, "Guid", REG_SZ, sz(&clsid));
    registry.set_value(
        key,
        "DirectPlay8Priority",
        REG_DWORD,
        priority.to_le_bytes().to_vec(),
    );
    registry.set_value(
        key,
        "DirectPlay8InitFlags",
        REG_DWORD,
        flags.to_le_bytes().to_vec(),
    );
    for subkey in subkeys {
        registry.create(key, subkey);
    }
    com::S_OK
}

/// DllUnregisterServer: the helper's class and ProgIDs go, and its
/// DirectPlayNATHelp key's values and subkeys, while the key stays.
/// E_FAIL, with nothing deleted, when the class's key isn't there.
pub fn unregister(cpu: &mut Cpu, helper: Helper) -> u32 {
    let (_, progid, key_name, _, _, _) = helper.names();
    let clsid = helper.clsid().to_string();
    let registry = registry::get(cpu);
    let (Some(classes), Some(machine)) = (
        root(registry, HKEY_CLASSES_ROOT),
        root(registry, HKEY_LOCAL_MACHINE),
    ) else {
        return E_UNEXPECTED;
    };
    let Some(class) = registry
        .child(classes, "CLSID")
        .and_then(|all| registry.child(all, &clsid))
    else {
        return E_FAIL;
    };
    registry.delete(class);
    for name in [progid.to_string(), format!("{progid}.1")] {
        if let Some(key) = registry.child(classes, &name) {
            registry.delete(key);
        }
    }
    let key = ["Software", "Microsoft", "DirectPlayNATHelp", key_name]
        .into_iter()
        .try_fold(machine, |key, name| registry.child(key, name));
    if let Some(key) = key {
        for value in ["Guid", "DirectPlay8Priority", "DirectPlay8InitFlags"] {
            registry.delete_value(key, value);
        }
        while let Some(&subkey) = registry.key(key).children.first() {
            registry.delete(subkey);
        }
    }
    com::S_OK
}

/// The helper of the number the file's code passes first, as
/// directx_files.rs numbers them.
fn helper_of(args: &[u32]) -> Option<Helper> {
    args.first().copied().and_then(Helper::of)
}

/// Where the NAT helpers' files find DPNET's function for each of
/// directx_files.rs's NAT_HELPER_EXPORTS, in its order, in the image of
/// DPNET a process started now gets.
pub fn entries(bus: &crate::bus::Bus) -> crate::win32::directx_files::NatEntries {
    [
        "NatHelpCreate",
        "NatHelpRegisterServer",
        "NatHelpCanUnloadNow",
        "NatHelpGetClassObject",
        "NatHelpUnregisterServer",
    ]
    .map(|name| {
        let api = super::APIS
            .iter()
            .position(|a| a.name == name)
            .expect("DPNET has the NAT helpers' functions");
        crate::win32::stub_tables::address_for_new(bus, super::dll_index(), api)
    })
}

/// DllRegisterServer() of the helper `args[0]`.
pub fn register_server(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(helper_of(args).map_or(E_UNEXPECTED, |h| register(cpu, h)))
}

/// DllUnregisterServer() of the helper `args[0]`.
pub fn unregister_server(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(helper_of(args).map_or(E_UNEXPECTED, |h| unregister(cpu, h)))
}

/// DllCanUnloadNow() of a helper: S_OK, whatever is alive.
pub fn can_unload_now(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(com::S_OK)
}

/// The GUID at `at`; None, with an access violation raised that the
/// program gets, where it can't be read, as the real helpers fault there.
fn read_guid(cpu: &mut Cpu, at: u32) -> Option<Guid> {
    let mut bytes = [0; 16];
    if !cpu.bus.guest_probe(at, 16, false) {
        return None;
    }
    cpu.bus.guest_read_bytes(at, &mut bytes);
    Some(Guid(bytes))
}

/// Whether the out pointer `out` can be written; false, with an access
/// violation raised, where it can't.
fn out_writable(cpu: &mut Cpu, out: u32) -> bool {
    cpu.bus.guest_probe(out, 4, true)
}

/// The two interfaces of the object besides IUnknown, by the IIDs the
/// real DLLs hold next to their classes' CLSIDs: IDirectPlayNATHelp's,
/// as the DirectX 8.1 SDK's dpnathlp.h gives it, and the one after it.
pub const IID_NAT_HELP: Guid = Guid::new(
    0x1549_40B6,
    0x2278,
    0x4A2F,
    [0x91, 0x01, 0x9B, 0xA9, 0xF4, 0x31, 0xF6, 0x03],
);
pub const IID_NAT_HELP_2: Guid = Guid::new(
    0x1549_40B7,
    0x2278,
    0x4A2F,
    [0x91, 0x01, 0x9B, 0xA9, 0xF4, 0x31, 0xF6, 0x03],
);

/// Whether the object has the interface `iid`.
pub(super) fn has_interface(iid: &Guid) -> bool {
    [com::IID_IUNKNOWN, IID_NAT_HELP, IID_NAT_HELP_2].contains(iid)
}

/// DirectPlayNATHelpCreate(riid, ppv) of a helper: a new object, as the
/// interface `riid` asks, at `ppv`.
pub fn create(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [_, iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(iid) = read_guid(cpu, iid) else {
        return Some(E_INVALIDARG);
    };
    if !out_writable(cpu, out) {
        return Some(E_INVALIDARG);
    }
    // The call came through DPNET's stub, so DPNET, whose code the
    // object's methods are, is in the process.
    Some(super::create_nat_helper(cpu, &iid, out))
}

/// DllGetClassObject(rclsid, riid, ppv) of a helper: OLE32's class
/// factory of its class.
pub fn get_class_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [helper, clsid, iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(clsid) = read_guid(cpu, clsid) else {
        return Some(E_INVALIDARG);
    };
    let Some(iid) = read_guid(cpu, iid) else {
        return Some(E_INVALIDARG);
    };
    if !out_writable(cpu, out) {
        return Some(E_INVALIDARG);
    }
    cpu.bus.guest_write_32(out, 0);
    let own = Helper::of(helper).map(Helper::clsid);
    match com::find_class(&clsid) {
        Some((index, _)) if own == Some(clsid) => {
            Some(crate::win32::ole32::new_factory(cpu, index, &iid, out))
        }
        _ => Some(CLASS_E_CLASSNOTAVAILABLE),
    }
}

/// Whether `class` is one of the helpers', which COM makes through the
/// file the registry names, as Windows does: not as a built-in class.
pub fn is_nat_class(clsid: &Guid) -> bool {
    Helper::ALL.iter().any(|h| h.clsid() == *clsid)
}

/// DPNHERR_ results, MAKE_HRESULT(1, 0x15, 0xF000 + code) in the DirectX
/// SDK's dpnathlp.h, as the real objects give them.
const fn dpnherr(code: u32) -> u32 {
    0x8015_F000 | code
}
const DPNHERR_ALREADYINITIALIZED: u32 = dpnherr(0x10);
const DPNHERR_NOTINITIALIZED: u32 = dpnherr(0x70);
const DPNHERR_SERVERNOTAVAILABLE: u32 = dpnherr(0xA0);
const DPNHERR_INVALIDPOINTER: u32 = com::E_POINTER;

/// GetCaps's DPNHGETCAPS_UPDATESERVERSTATUS, with which it also gives the
/// time until the next GetCaps.
const DPNHGETCAPS_UPDATESERVERSTATUS: u32 = 1;
/// That time: the real objects give 25 seconds, less the few
/// milliseconds since Initialize.
const GETCAPS_INTERVAL_MS: u32 = 25_000;
/// The lease time left that GetCaps and GetRegisteredAddresses give with
/// no port mapped on a server, INFINITE.
const NO_LEASE: u32 = 0xFFFF_FFFF;

/// The object `this` is, if it is a NAT helper's, and whether it is
/// initialized; else the method's result.
fn nat_object(cpu: &mut Cpu, this: u32) -> Result<(usize, bool), u32> {
    match object_of(cpu, this) {
        Ok((id, Class::NatHelp)) => Ok((id, object(cpu, id).initialized)),
        Ok(_) => Err(super::DPNERR_INVALIDOBJECT),
        Err(e) => Err(e),
    }
}

/// The id of the initialized object `this`, or the method returns:
/// DPNHERR_NOTINITIALIZED before Initialize and after Close, as GetCaps
/// and Close do on the real objects.
macro_rules! initialized_helper {
    ($cpu:expr, $this:expr) => {
        match nat_object($cpu, $this) {
            Ok((id, true)) => id,
            Ok((_, false)) => return Some(DPNHERR_NOTINITIALIZED),
            Err(e) => return Some(e),
        }
    };
}

/// QueryInterface(this, iid, out): the object itself for IUnknown and its
/// two interfaces; E_NOINTERFACE for another, with `out` left as it was.
pub(super) fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let id = match nat_object(cpu, this) {
        Ok((id, _)) => id,
        Err(e) => return Some(e),
    };
    let Some(iid) = read_guid(cpu, iid) else {
        return Some(E_INVALIDARG);
    };
    if !has_interface(&iid) {
        return Some(E_NOINTERFACE);
    }
    if !out_writable(cpu, out) {
        return Some(E_INVALIDARG);
    }
    object(cpu, id).refs += 1;
    cpu.bus.guest_write_32(out, this);
    Some(DPN_OK)
}

/// Initialize(this, flags): DPNHERR_ALREADYINITIALIZED the second time.
pub(super) fn initialize(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    match nat_object(cpu, args[0]) {
        Ok((_, true)) => Some(DPNHERR_ALREADYINITIALIZED),
        Ok((id, false)) => {
            object(cpu, id).initialized = true;
            Some(DPN_OK)
        }
        Err(e) => Some(e),
    }
}

/// Close(this, flags).
pub(super) fn close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let id = initialized_helper!(cpu, args[0]);
    object(cpu, id).initialized = false;
    Some(DPN_OK)
}

/// GetCaps(this, caps, flags): DPNHCAPS with no flags (no server found),
/// no registered port and no lease, and with
/// DPNHGETCAPS_UPDATESERVERSTATUS the time until the next call.
pub(super) fn get_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, caps, flags] = args[..] else {
        return Some(E_INVALIDARG);
    };
    initialized_helper!(cpu, this);
    let size = if flags & DPNHGETCAPS_UPDATESERVERSTATUS != 0 {
        20
    } else {
        16
    };
    if caps == 0 || !cpu.bus.guest_probe(caps, size, true) {
        cpu.bus.take_access_violation();
        return Some(DPNHERR_INVALIDPOINTER);
    }
    cpu.bus.guest_write_32(caps + 4, 0);
    cpu.bus.guest_write_32(caps + 8, 0);
    cpu.bus.guest_write_32(caps + 12, NO_LEASE);
    if flags & DPNHGETCAPS_UPDATESERVERSTATUS != 0 {
        cpu.bus.guest_write_32(caps + 16, GETCAPS_INTERVAL_MS);
    }
    Some(DPN_OK)
}

/// RegisterPorts(this, addresses, size, count, lease, handle, flags):
/// S_OK and a handle, as the real objects give with no server, which
/// the other methods take back. One handle serves every registration of
/// the object, the address of its interface: nothing is mapped, so
/// there is nothing to tell them apart by.
pub(super) fn register_ports(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, _, _, _, _, handle, _] = args[..] else {
        return Some(E_INVALIDARG);
    };
    initialized_helper!(cpu, this);
    if !com::write_out(cpu, handle, this) {
        cpu.bus.take_access_violation();
        return Some(DPNHERR_INVALIDPOINTER);
    }
    Some(DPN_OK)
}

/// GetRegisteredAddresses(this, handle, addresses, size, types, lease,
/// flags): DPNHERR_SERVERNOTAVAILABLE, with no address type and no
/// lease, and the addresses and their size as they were.
pub(super) fn get_registered_addresses(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, _, _, _, types, lease, _] = args[..] else {
        return Some(E_INVALIDARG);
    };
    initialized_helper!(cpu, this);
    com::write_out(cpu, types, 0);
    com::write_out(cpu, lease, NO_LEASE);
    Some(DPNHERR_SERVERNOTAVAILABLE)
}

/// DeregisterPorts(this, handle, flags).
pub(super) fn deregister_ports(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    initialized_helper!(cpu, args[0]);
    Some(DPN_OK)
}

/// ExtendRegisteredPortsLease(this, handle, lease, flags).
pub(super) fn extend_lease(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    initialized_helper!(cpu, args[0]);
    Some(DPN_OK)
}

/// QueryAddress(this, source, query, response, size, flags): there is no
/// server to ask.
pub(super) fn query_address(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    initialized_helper!(cpu, args[0]);
    Some(DPNHERR_SERVERNOTAVAILABLE)
}

/// SetAlertEvent(this, event, flags) and SetAlertIOCompletionPort(this,
/// port, key, threads, flags): E_INVALIDARG (DPNHERR_INVALIDPARAM) for no
/// event, as the real SetAlertEvent gives; nothing will ever be alerted
/// of otherwise. The probe checked SetAlertEvent with NULL alone.
pub(super) fn set_alert(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, handle, ..] = args[..] else {
        return Some(E_INVALIDARG);
    };
    initialized_helper!(cpu, this);
    Some(if handle == 0 { E_INVALIDARG } else { DPN_OK })
}
