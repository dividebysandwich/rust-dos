//! DirectPlay 8's NAT helpers, DPNHPAST.DLL and DPNHUPNP.DLL, whose
//! files directx_files.rs makes: what their five functions do, which the
//! files' code passes on to DPNET's (`entries`) with the helper's number
//! first, and their object, IDirectPlayNATHelp, on a machine whose
//! network finds no NAT server, as the built-in WinSock's (wsock32.rs)
//! never does. Each does what the real one does on Windows 98 SE with
//! DirectX 9.0c in 86Box, with no network card, in the calls
//! fixtures/probe-dpnh-win98 makes (its README lists them); the two
//! helpers do the same but for their names and registry keys. They model
//! a machine with no network adapter: with rust-dos's LAN switch the
//! guest has an address on a LAN with no gateway, which no probe has
//! tried (#4826).
//!
//! - DirectX 8.1's and 9.0c's setups register both helpers, and the
//!   registry of a fresh installation with that DirectX has them (`seed`).
//!   DllRegisterServer writes the helper's class under HKCR\CLSID, its
//!   two ProgIDs and its key under HKLM\Software\Microsoft\
//!   DirectPlayNATHelp, and returns S_OK, also when they are there.
//!   DllUnregisterServer deletes all but the last key, which it leaves
//!   empty, and returns S_OK; E_FAIL when the class's key isn't there.
//! - DllCanUnloadNow returns S_FALSE while an object of the helper lives,
//!   S_OK otherwise, also while a class factory lives or is locked.
//! - DllGetClassObject gives OLE32's class factory of the helper's own
//!   class (`ole32::new_factory`), for IClassFactory and IUnknown; for
//!   another interface E_NOINTERFACE, and for another class, the other
//!   helper's included, CLASS_E_CLASSNOTAVAILABLE, with NULL stored.
//!   The factory's CreateInstance makes the object, and refuses an outer
//!   object with CLASS_E_NOAGGREGATION; its LockServer gives
//!   CO_E_NOTINITIALIZED in a thread without COM, S_OK in one with it
//!   (ole32.rs).
//! - DirectPlayNATHelpCreate makes the object for IUnknown and the two
//!   interfaces whose IIDs the real DLLs hold,
//!   {154940B6-2278-4A2F-9101-9BA9F431F603} and {154940B7-...}, and
//!   returns E_NOINTERFACE with NULL stored for any other.
//! - Both fault on a NULL GUID or out pointer, as the real ones do.
//!
//! The registry gives the helpers to COM by their files, as Windows does
//! (`is_nat_class`), so CoCreateInstance of a helper's class loads its
//! file and calls its DllGetClassObject; with the class unregistered it
//! fails, as on Windows. A file of a helper's name that the drive's
//! system directory has, as a game's DirectX setup puts the real ones
//! there, is the one that loads (dll_files.rs).
//!
//! Where the probe didn't look, the object makes a choice that no
//! evidence backs yet (#4826): the order of the checks when two arguments
//! are bad, flags of dpnathlp.h the probe never passed (Initialize with
//! 3, and any flags to GetRegisteredAddresses, ExtendRegisteredPortsLease
//! and SetAlertIOCompletionPort), SetAlertEvent with a handle that isn't
//! an event, SetAlertIOCompletionPort with no alert event set, whether
//! Close drops the alert, QueryAddress before a GetCaps with
//! DPNHGETCAPS_UPDATESERVERSTATUS, GetRegisteredAddresses with NULL
//! buffers after one, DllUnregisterServer of a partial registration,
//! what RegisterPorts and DeregisterPorts count beyond the probe's one
//! address per set, and pointers that aren't NULL but can't be read or
//! written outside GetCaps and RegisterPorts, which fault here where the
//! real helpers, which import IsBadReadPtr and IsBadWritePtr, may return
//! E_POINTER; QueryInterface's and the factory's CreateInstance's NULL
//! IID or out pointer among them.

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
    if write_registration(registry::get(cpu), helper) {
        com::S_OK
    } else {
        E_UNEXPECTED
    }
}

/// The registration DirectX 8.1's and 9.0c's setups leave, which
/// Windows 98 SE has with either (fixtures/probe-dpnh-win98, "[registry
/// before]"): both helpers' classes and ProgIDs, and their keys under
/// DirectPlayNATHelp, DPNHUPnP's first, as RegEnumKeyEx gives them there.
/// For the registry of a fresh installation whose DirectX has the
/// helpers (`registry::Registry::seeded`). A save state keeps its own
/// registry, so one made before the seed has no registration (#4826).
pub fn seed(registry: &mut Registry) {
    for helper in [Helper::Upnp, Helper::Past] {
        write_registration(registry, helper);
    }
}

/// Write what DllRegisterServer of `helper` writes; false when the
/// registry has no root key for it.
fn write_registration(registry: &mut Registry, helper: Helper) -> bool {
    let (name, progid, key_name, priority, flags, subkeys) = helper.names();
    let clsid = helper.clsid().to_string();
    let (Some(classes), Some(machine)) = (
        root(registry, HKEY_CLASSES_ROOT),
        root(registry, HKEY_LOCAL_MACHINE),
    ) else {
        return false;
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
    true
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
    let [helper, iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(helper) = Helper::of(helper) else {
        return Some(E_UNEXPECTED);
    };
    let Some(iid) = read_guid(cpu, iid) else {
        return Some(E_INVALIDARG);
    };
    if !out_writable(cpu, out) {
        return Some(E_INVALIDARG);
    }
    // The call came through DPNET's stub, so DPNET, whose code the
    // object's methods are, is in the process.
    Some(make(cpu, helper, &iid, out))
}

/// A new object of `helper`, for IUnknown and its two interfaces
/// (`has_interface`); E_NOINTERFACE, with NULL stored, for any other.
pub(super) fn make(cpu: &mut Cpu, helper: Helper, iid: &Guid, out: u32) -> u32 {
    if !has_interface(iid) {
        com::write_out(cpu, out, 0);
        return E_NOINTERFACE;
    }
    new_object(cpu, helper, out)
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
const DPNHERR_INVALIDFLAGS: u32 = dpnherr(0x30);
const DPNHERR_NOTINITIALIZED: u32 = dpnherr(0x70);
const DPNHERR_SERVERNOTAVAILABLE: u32 = dpnherr(0xA0);
/// What GetRegisteredAddresses gives for a registration of an object
/// that no GetCaps with DPNHGETCAPS_UPDATESERVERSTATUS has run on: the
/// probe's third round got it there, with NULL buffers, and got
/// DPNHERR_SERVERNOTAVAILABLE with buffers after such a GetCaps. Which
/// of the two makes the difference the probe doesn't tell; the stand-in
/// gives it whenever no such GetCaps ran, buffers or not.
const DPNHERR_UPDATESERVERSTATUS: u32 = dpnherr(0xC0);
const DPNHERR_INVALIDPOINTER: u32 = com::E_POINTER;

/// GetCaps's DPNHGETCAPS_UPDATESERVERSTATUS, with which it also gives the
/// time until the next GetCaps.
const DPNHGETCAPS_UPDATESERVERSTATUS: u32 = 1;
/// DPNHCAPS' size, the only one GetCaps takes.
const CAPS_SIZE: u32 = 20;
/// The time until the next GetCaps that GetCaps gives, the same each
/// time (the emulator's choice). The real objects give 25,000 ms the
/// first time after Initialize, more each time
/// a GetCaps with DPNHGETCAPS_UPDATESERVERSTATUS follows with no server
/// (32,588 at once after it, 61,173 two seconds later), and under a
/// second once a port is registered (fixtures/probe-dpnh-win98, third
/// round). A program takes it as a hint to call again; giving the first
/// value each time costs it nothing.
const GETCAPS_INTERVAL_MS: u32 = 25_000;
/// The lease time left that GetCaps and GetRegisteredAddresses give with
/// no port mapped on a server, INFINITE.
const NO_LEASE: u32 = 0xFFFF_FFFF;
/// The flags Initialize and RegisterPorts take, those of dpnathlp.h; the
/// probe saw 80000000h refused with DPNHERR_INVALIDFLAGS and 0 taken, and
/// no other.
const INITIALIZE_FLAGS: u32 = 0x3;
const REGISTER_FLAGS: u32 = 0x7;
/// The size of one address RegisterPorts takes, a SOCKADDR_IN.
const ADDRESS_SIZE: u32 = 16;

/// The state of a NAT helper's object in DPNET's `Object`, whose fields
/// it shares with DPNET's objects: which helper made it, whether a GetCaps
/// with DPNHGETCAPS_UPDATESERVERSTATUS has ever run on it, which Close
/// doesn't undo (the real object writes the interval after Close and
/// Initialize, where a new one leaves it), and whether an alert event or
/// port is set, in `caps`; and its registrations in `components`, one
/// for each set of addresses, with its count of registrations in `kind`
/// and its handle and addresses in `data`.
const HELPER: usize = 0;
const UPDATED: usize = 1;
const ALERT: usize = 3;

/// A new object of `helper`, given as IUnknown at `out`.
pub(super) fn new_object(cpu: &mut Cpu, helper: Helper, out: u32) -> u32 {
    let Some((id, this)) = super::new_object(cpu, Class::NatHelp) else {
        com::write_out(cpu, out, 0);
        return com::E_OUTOFMEMORY;
    };
    object(cpu, id).caps = [helper as u32, 0, 0, 0];
    com::write_out(cpu, out, this);
    DPN_OK
}

/// DllCanUnloadNow() of a helper: S_FALSE while the process has an object
/// the helper made, S_OK otherwise, whatever class factories or locks
/// there are.
pub fn can_unload_now(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(helper) = helper_of(args) else {
        return Some(E_UNEXPECTED);
    };
    let pid = crate::win32::user32::current_pid(cpu);
    let lives = super::objects(cpu).iter().flatten().any(|o| {
        o.pid == pid && o.class == Class::NatHelp as u8 && o.caps[HELPER] == helper as u32
    });
    Some(if lives { com::S_FALSE } else { com::S_OK })
}

/// Whether `len` bytes at `at` can be written; false, with the access
/// violation taken, where they can't, for a method that returns
/// DPNHERR_INVALIDPOINTER there.
fn writable(cpu: &mut Cpu, at: u32, len: u32) -> bool {
    if at != 0 && cpu.bus.guest_probe(at, len as usize, true) {
        return true;
    }
    cpu.bus.take_access_violation();
    false
}

/// The same for reading.
fn readable(cpu: &mut Cpu, at: u32, len: u32) -> bool {
    if at != 0 && cpu.bus.guest_probe(at, len as usize, false) {
        return true;
    }
    cpu.bus.take_access_violation();
    false
}

/// The object `this` is, if it is a NAT helper's, and whether it is
/// initialized; else the method's result.
fn nat_object(cpu: &mut Cpu, this: u32) -> Result<(usize, bool), u32> {
    match object_of(cpu, this) {
        Ok((id, Class::NatHelp)) => Ok((id, object(cpu, id).initialized)),
        Ok(_) => Err(super::DPNERR_INVALIDOBJECT),
        Err(e) => Err(e),
    }
}

/// The id of the object `this`, or the method returns its error.
macro_rules! nat_id {
    ($cpu:expr, $this:expr) => {
        match nat_object($cpu, $this) {
            Ok((id, _)) => id,
            Err(e) => return Some(e),
        }
    };
}

/// The method returns DPNHERR_NOTINITIALIZED before Initialize and after
/// Close.
macro_rules! initialized {
    ($cpu:expr, $id:expr) => {
        if !object($cpu, $id).initialized {
            return Some(DPNHERR_NOTINITIALIZED);
        }
    };
}

/// The place in the object's registrations of the one whose handle is
/// `handle`.
fn registration(cpu: &mut Cpu, id: usize, handle: u32) -> Option<usize> {
    object(cpu, id)
        .components
        .iter()
        .position(|r| r.data[..4] == handle.to_le_bytes())
}

/// The object's registrations go, and their handles' blocks: at Close,
/// and when its last reference goes.
pub(super) fn forget_registrations(cpu: &mut Cpu, id: usize) {
    let gone = std::mem::take(&mut object(cpu, id).components);
    for r in gone {
        let handle = u32::from_le_bytes(r.data[..4].try_into().unwrap());
        crate::win32::with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, handle));
    }
}

/// QueryInterface(this, iid, out): the object itself for IUnknown and its
/// two interfaces; E_NOINTERFACE for another, with `out` left as it was.
pub(super) fn query_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let id = nat_id!(cpu, this);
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

/// Initialize(this, flags): DPNHERR_INVALIDFLAGS for a flag it doesn't
/// know, DPNHERR_ALREADYINITIALIZED the second time.
pub(super) fn initialize(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, flags] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let id = nat_id!(cpu, this);
    if flags & !INITIALIZE_FLAGS != 0 {
        return Some(DPNHERR_INVALIDFLAGS);
    }
    let o = object(cpu, id);
    if o.initialized {
        return Some(DPNHERR_ALREADYINITIALIZED);
    }
    o.initialized = true;
    Some(DPN_OK)
}

/// Close(this, flags): its registrations go, and Initialize may run
/// again. Dropping the alert is the emulator's choice (#4826); whether a
/// status GetCaps ran stays, as on the real object.
pub(super) fn close(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, flags] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let id = nat_id!(cpu, this);
    if flags != 0 {
        return Some(DPNHERR_INVALIDFLAGS);
    }
    initialized!(cpu, id);
    forget_registrations(cpu, id);
    let o = object(cpu, id);
    o.initialized = false;
    o.caps[ALERT] = 0;
    Some(DPN_OK)
}

/// GetCaps(this, caps, flags): DPNHCAPS with no flags (no server found),
/// the number of registrations' handles as the registered ports and no
/// lease, and the time until the next GetCaps once a GetCaps with
/// DPNHGETCAPS_UPDATESERVERSTATUS has run on the object, Close or not.
/// The probe registered one address per call, so whether the real
/// objects count handles or ports it doesn't tell; counting handles is
/// the emulator's choice (#4826). The checks go in the order the probe
/// found them in: the pointer, the size and the flags before whether the
/// object is initialized.
pub(super) fn get_caps(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, caps, flags] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let id = nat_id!(cpu, this);
    if !readable(cpu, caps, 4) {
        return Some(DPNHERR_INVALIDPOINTER);
    }
    if cpu.bus.guest_read_32(caps) != CAPS_SIZE {
        return Some(E_INVALIDARG);
    }
    if !writable(cpu, caps, CAPS_SIZE) {
        return Some(DPNHERR_INVALIDPOINTER);
    }
    if flags & !DPNHGETCAPS_UPDATESERVERSTATUS != 0 {
        return Some(DPNHERR_INVALIDFLAGS);
    }
    initialized!(cpu, id);
    let o = object(cpu, id);
    if flags & DPNHGETCAPS_UPDATESERVERSTATUS != 0 {
        o.caps[UPDATED] = 1;
    }
    let updated = o.caps[UPDATED] != 0;
    let registered = o.components.len() as u32;
    cpu.bus.guest_write_32(caps + 4, 0);
    cpu.bus.guest_write_32(caps + 8, registered);
    cpu.bus.guest_write_32(caps + 12, NO_LEASE);
    if updated {
        cpu.bus.guest_write_32(caps + 16, GETCAPS_INTERVAL_MS);
    }
    Some(DPN_OK)
}

/// RegisterPorts(this, addresses, size, count, lease, handle, flags):
/// S_OK and a handle, as the real objects give with no server. A set of
/// addresses registered already gives that registration's handle and
/// counts one more registration of it; another set gets a block of the
/// process heap as its handle, as the real objects' handles are distinct
/// blocks. The real objects refused a size of 8 for one address; that a
/// size must be 16 per address in every other case is the emulator's
/// choice, as is comparing the addresses' bytes whole (#4826).
pub(super) fn register_ports(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, addresses, size, count, lease, handle, flags] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let id = nat_id!(cpu, this);
    if !writable(cpu, handle, 4) {
        return Some(DPNHERR_INVALIDPOINTER);
    }
    if count == 0 || size != count.saturating_mul(ADDRESS_SIZE) || lease == 0 {
        return Some(E_INVALIDARG);
    }
    if !readable(cpu, addresses, size) {
        return Some(DPNHERR_INVALIDPOINTER);
    }
    if flags & !REGISTER_FLAGS != 0 {
        return Some(DPNHERR_INVALIDFLAGS);
    }
    initialized!(cpu, id);
    let mut bytes = vec![0; size as usize];
    cpu.bus.guest_read_bytes(addresses, &mut bytes);
    let found = object(cpu, id)
        .components
        .iter()
        .position(|r| r.data[4..] == bytes[..]);
    let at = match found {
        Some(at) => {
            object(cpu, id).components[at].kind += 1;
            u32::from_le_bytes(object(cpu, id).components[at].data[..4].try_into().unwrap())
        }
        None => {
            let at = crate::win32::ole32::task_alloc(cpu, ADDRESS_SIZE);
            if at == 0 {
                return Some(com::E_OUTOFMEMORY);
            }
            let mut data = at.to_le_bytes().to_vec();
            data.extend(bytes);
            object(cpu, id).components.push(super::address::Component {
                name: String::new(),
                kind: 1,
                data,
            });
            at
        }
    };
    cpu.bus.guest_write_32(handle, at);
    Some(DPN_OK)
}

/// GetRegisteredAddresses(this, handle, addresses, size, types, lease,
/// flags): E_INVALIDARG for a handle of no registration, as the real
/// objects give before Initialize and after Close too. Then
/// DPNHERR_UPDATESERVERSTATUS until a GetCaps with
/// DPNHGETCAPS_UPDATESERVERSTATUS, and DPNHERR_SERVERNOTAVAILABLE after
/// it, with no address type and no lease, and the addresses and their
/// size as they were.
pub(super) fn get_registered_addresses(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, handle, _, _, types, lease, _] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let id = nat_id!(cpu, this);
    if registration(cpu, id, handle).is_none() {
        return Some(E_INVALIDARG);
    }
    if object(cpu, id).caps[UPDATED] == 0 {
        return Some(DPNHERR_UPDATESERVERSTATUS);
    }
    com::write_out(cpu, types, 0);
    com::write_out(cpu, lease, NO_LEASE);
    Some(DPNHERR_SERVERNOTAVAILABLE)
}

/// DeregisterPorts(this, handle, flags): one registration of the handle's
/// addresses goes, and the handle with the last; E_INVALIDARG for a handle
/// of none. The probe saw one DeregisterPorts of a handle registered twice
/// leave the count of GetCaps as it was; the rest of the count is the
/// emulator's choice (#4826).
pub(super) fn deregister_ports(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, handle, flags] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let id = nat_id!(cpu, this);
    let Some(at) = registration(cpu, id, handle) else {
        return Some(E_INVALIDARG);
    };
    if flags != 0 {
        return Some(DPNHERR_INVALIDFLAGS);
    }
    let o = object(cpu, id);
    o.components[at].kind -= 1;
    if o.components[at].kind == 0 {
        o.components.remove(at);
        crate::win32::with_process(cpu, |p, bus| p.heap.free(&p.memory, bus, handle));
    }
    Some(DPN_OK)
}

/// ExtendRegisteredPortsLease(this, handle, lease, flags): E_INVALIDARG
/// for a handle of no registration.
pub(super) fn extend_lease(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, handle, _, flags] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let id = nat_id!(cpu, this);
    if registration(cpu, id, handle).is_none() {
        return Some(E_INVALIDARG);
    }
    if flags != 0 {
        return Some(DPNHERR_INVALIDFLAGS);
    }
    Some(DPN_OK)
}

/// QueryAddress(this, source, query, response, size, flags): there is no
/// server to ask. DPNHERR_INVALIDPOINTER where an address is NULL: the
/// real objects give it with all three NULL; one NULL, unreadable
/// addresses and other sizes are untried (#4826).
pub(super) fn query_address(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, source, query, response, ..] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let id = nat_id!(cpu, this);
    if source == 0 || query == 0 || response == 0 {
        return Some(DPNHERR_INVALIDPOINTER);
    }
    initialized!(cpu, id);
    Some(DPNHERR_SERVERNOTAVAILABLE)
}

/// SetAlertEvent(this, event, flags): E_INVALIDARG for no event, and the
/// event is kept, which nothing will ever set; E_FAIL once an event is.
pub(super) fn set_alert_event(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, event, flags] = args[..] else {
        return Some(E_INVALIDARG);
    };
    set_alert(cpu, this, event, flags)
}

/// SetAlertIOCompletionPort(this, port, key, threads, flags): as
/// SetAlertEvent with the port.
pub(super) fn set_alert_port(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [this, port, _, _, flags] = args[..] else {
        return Some(E_INVALIDARG);
    };
    set_alert(cpu, this, port, flags)
}

fn set_alert(cpu: &mut Cpu, this: u32, handle: u32, flags: u32) -> Option<u32> {
    let id = nat_id!(cpu, this);
    if handle == 0 {
        return Some(E_INVALIDARG);
    }
    if flags != 0 {
        return Some(DPNHERR_INVALIDFLAGS);
    }
    initialized!(cpu, id);
    let o = object(cpu, id);
    if o.caps[ALERT] != 0 {
        return Some(E_FAIL);
    }
    o.caps[ALERT] = 1;
    Some(DPN_OK)
}
