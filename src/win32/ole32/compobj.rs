//! COM's library, after Wine's dlls/ole32/compobj.c: apartments
//! (CoInitializeEx and its rules), class objects registered with
//! CoRegisterClassObject, the in-process servers the registry names
//! (HKEY_CLASSES_ROOT\CLSID\{clsid}\InprocServer32), ProgIDs, proxy/stub
//! classes, and marshalling between threads of one process.
//!
//! A thread's apartment is single-threaded (COINIT_APARTMENTTHREADED,
//! and CoInitialize's) or the process's multithreaded one; a thread that
//! didn't initialize COM may use it while another thread of its process
//! is in the multithreaded apartment.
//!
//! CoMarshalInterface exports the interface (rpc.rs) and writes the
//! export's id to the stream. CoUnmarshalInterface gives a thread of the
//! object's apartment the object itself. Another thread gets a proxy
//! when the object is of a single-threaded apartment, as InstallShield
//! 6's engine has its user interface object made in a thread of its own
//! and calls it from the thread that copies the files: the methods run
//! in the object's thread when it next gets messages, as on Windows, so
//! the windows they make are that thread's and are painted while the
//! other works. An object of the multithreaded apartment, or of an
//! interface with no type library or proxy/stub DLL to copy its calls,
//! is called directly by any thread of its process.
//!
//! Wine's compobj.c is under the LGPL 2.1 or later: Copyright 1995 Martin
//! von Loewis, Copyright 1998 Justin Bradford, Copyright 1999 Francis
//! Beaudet, Copyright 1999 Sylvain St-Germain, Copyright 2002 Marcus
//! Meissner, Copyright 2004 Mike Hearn, Copyright 2005-2006 Robert Shearman
//! (for CodeWeavers).

use super::{calls, state};
use crate::cpu::Cpu;
use crate::win32::com::{
    self, CO_E_NOTINITIALIZED, E_HANDLE, E_INVALIDARG, E_OUTOFMEMORY, Guid, IID_ICLASSFACTORY,
    REGDB_E_CLASSNOTREG, S_FALSE, S_OK,
};
use crate::win32::kernel32;
use crate::win32::registry::{self, HKEY_CLASSES_ROOT};
use crate::win32::stubs;
use crate::win32::task::{Next, Task};
use crate::win32::user32::{current_pid, current_tid};

const RPC_E_CHANGED_MODE: u32 = 0x8001_0106;
pub(super) const RPC_E_WRONG_THREAD: u32 = 0x8001_010E;
const CO_E_NOT_SUPPORTED: u32 = 0x8000_4021;
const CO_E_CLASSSTRING: u32 = 0x8004_01F3;
const CO_E_DLLNOTFOUND: u32 = 0x8004_01F8;
const CO_E_ERRORINDLL: u32 = 0x8004_01F9;
const REGDB_E_IIDNOTREG: u32 = 0x8004_0155;
const STG_E_READFAULT: u32 = 0x8003_001E;

const COINIT_APARTMENTTHREADED: u32 = 0x2;
const CLSCTX_INPROC_SERVER: u32 = 0x1;
const CLSCTX_LOCAL_SERVER: u32 = 0x4;

/// The methods of IUnknown and the others called here, by their places
/// in the vtables.
const QUERY_INTERFACE: u32 = 0;
pub(super) const ADD_REF: u32 = 1;
pub(super) const RELEASE: u32 = 2;
const CREATE_INSTANCE: u32 = 3;
const STREAM_READ: u32 = 3;
const STREAM_WRITE: u32 = 4;
const STREAM_SEEK: u32 = 5;

/// A thread's apartment.
#[derive(Clone, Debug, Default)]
pub struct Apartment {
    tid: u32,
    pid: u32,
    /// CoInitialize calls not yet undone.
    count: u32,
    /// OleInitialize calls not yet undone.
    ole: u32,
    multithreaded: bool,
    /// The message filter CoRegisterMessageFilter set.
    filter: u32,
}

/// A class object CoRegisterClassObject registered.
#[derive(Clone, Debug, Default)]
pub struct Registered {
    cookie: u32,
    clsid: Vec<u8>,
    object: u32,
    context: u32,
    tid: u32,
    pid: u32,
    /// REGCLS: whether one client (REGCLS_SINGLEUSE) or many may get it,
    /// and whether it is suspended until CoResumeClassObjects.
    flags: super::Added<u32>,
    /// A client of another process got it: one registered for a single
    /// use is no longer found.
    used: super::Added<bool>,
}

/// A proxy/stub class CoRegisterPSClsid set for a thread's apartment.
#[derive(Clone, Debug, Default)]
pub struct PsClass {
    tid: u32,
    iid: Vec<u8>,
    clsid: Vec<u8>,
}

/// COM's state of the threads and processes.
#[derive(Clone, Debug, Default)]
pub struct Com {
    apartments: Vec<Apartment>,
    registered: Vec<Registered>,
    next_cookie: u32,
    ps_classes: Vec<PsClass>,
    /// Each local server's count of CoAddRefServerProcess: (process,
    /// count).
    server_refs: super::Added<Vec<(u32, u32)>>,
}

fn com_state(cpu: &mut Cpu) -> &mut Com {
    &mut state(cpu).com
}

/// A process ended: its threads' apartments and registrations go.
pub fn process_ended(cpu: &mut Cpu, pid: u32, tids: &[u32]) {
    let com = com_state(cpu);
    com.apartments.retain(|a| a.pid != pid);
    com.registered.retain(|r| r.pid != pid);
    com.ps_classes.retain(|p| !tids.contains(&p.tid));
    com.server_refs.0.retain(|&(p, _)| p != pid);
}

fn apartment(cpu: &mut Cpu) -> Option<&mut Apartment> {
    let tid = current_tid(cpu);
    com_state(cpu).apartments.iter_mut().find(|a| a.tid == tid)
}

/// Whether the running thread may use COM: it initialized it, or its
/// process has a multithreaded apartment it belongs to.
pub fn initialized(cpu: &mut Cpu) -> bool {
    let (tid, pid) = (current_tid(cpu), current_pid(cpu));
    let apartments = &com_state(cpu).apartments;
    apartments.iter().any(|a| a.tid == tid)
        || apartments.iter().any(|a| a.pid == pid && a.multithreaded)
}

/// Whether the thread `tid` is in a single-threaded apartment, which
/// the calls other threads make to its objects have to go to.
pub fn single_threaded(cpu: &mut Cpu, tid: u32) -> bool {
    com_state(cpu)
        .apartments
        .iter()
        .any(|a| a.tid == tid && !a.multithreaded)
}

/// Whether the running thread is in its process's multithreaded
/// apartment: it joined it with CoInitializeEx, or it never initialized
/// COM and the process has one.
pub fn in_multithreaded_apartment(cpu: &mut Cpu) -> bool {
    let (tid, pid) = (current_tid(cpu), current_pid(cpu));
    let apartments = &com_state(cpu).apartments;
    match apartments.iter().find(|a| a.tid == tid) {
        Some(a) => a.multithreaded,
        None => apartments.iter().any(|a| a.pid == pid && a.multithreaded),
    }
}

/// CoInitializeEx for `model`: S_FALSE when the thread had initialized
/// COM already, RPC_E_CHANGED_MODE when it did for the other model.
fn initialize(cpu: &mut Cpu, model: u32) -> u32 {
    let multithreaded = model & COINIT_APARTMENTTHREADED == 0;
    let (tid, pid) = (current_tid(cpu), current_pid(cpu));
    if let Some(a) = apartment(cpu) {
        if a.multithreaded != multithreaded {
            return RPC_E_CHANGED_MODE;
        }
        a.count += 1;
        return S_FALSE;
    }
    com_state(cpu).apartments.push(Apartment {
        tid,
        pid,
        count: 1,
        multithreaded,
        ..Apartment::default()
    });
    S_OK
}

/// CoInitialize(reserved).
pub fn co_initialize(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(initialize(cpu, COINIT_APARTMENTTHREADED))
}

/// CoInitializeEx(reserved, model).
pub fn co_initialize_ex(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(initialize(cpu, args[1]))
}

/// OleInitialize(reserved): COM for a single-threaded apartment, then
/// S_OK for the thread's first OleInitialize, S_FALSE after.
pub fn ole_initialize(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let result = initialize(cpu, COINIT_APARTMENTTHREADED);
    if result & 0x8000_0000 != 0 {
        return Some(result);
    }
    let Some(a) = apartment(cpu) else {
        return Some(result);
    };
    a.ole += 1;
    let first = a.ole == 1;
    super::dragdrop::ole_initialized(cpu);
    Some(if first { S_OK } else { S_FALSE })
}

/// CoUninitialize: the last one ends the thread's apartment, revoking
/// the class objects registered in it and, for a single-threaded one,
/// disconnecting the objects it exported (rpc.rs).
pub fn co_uninitialize(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let tid = current_tid(cpu);
    let com = com_state(cpu);
    let Some(i) = com.apartments.iter().position(|a| a.tid == tid) else {
        return Some(0);
    };
    com.apartments[i].count -= 1;
    if com.apartments[i].count > 0 {
        return Some(0);
    }
    let apartment = com.apartments.remove(i);
    com.ps_classes.retain(|p| p.tid != tid);
    let (revoked, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut com.registered)
        .into_iter()
        .partition(|r| r.tid == tid);
    com.registered = kept;
    let mut objects: Vec<u32> = revoked.iter().map(|r| r.object).collect();
    if !apartment.multithreaded {
        objects.extend(super::rpc::apartment_ended(cpu));
    }
    release_all(cpu, 0, objects.into_iter())
}

/// OleUninitialize.
pub fn ole_uninitialize(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if let Some(a) = apartment(cpu) {
        a.ole = a.ole.saturating_sub(1);
    }
    co_uninitialize(cpu, args)
}

/// CoDisconnectObject(object, reserved): the object's exports to other
/// processes go (rpc.rs), and with them COM's references to it, as
/// Windows drops its stub manager. Windows returns S_OK for an object it
/// never exported, as for one it did. Wine first asks the object for
/// IMarshal and leaves the work to its DisconnectObject; objects that
/// marshal themselves aren't exported here, so that step isn't taken.
pub fn co_disconnect_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[object, _reserved] = args else {
        unreachable!()
    };
    if object == 0 {
        return Some(E_INVALIDARG);
    }
    let released = super::rpc::disconnect(cpu, object);
    release_all(cpu, S_OK, released.into_iter())
}

/// CoLockObjectExternal(object, lock, last_unlock_releases): a strong
/// lock on the object, which keeps it alive for its clients, taken or
/// let go of, as Windows counts them in the object's stub manager. Here
/// each lock is a reference to the object's export as IUnknown, which
/// the Running Object Table holds too (rpc.rs `hold`), and the export
/// counts the locks apart from its other references, so an unlock lets
/// go of a lock's reference only. The export holds a reference of COM's
/// to the object. An object with IExternalConnection is told of each
/// lock: AddConnection(EXTCONN_STRONG, 0) or
/// ReleaseConnection(EXTCONN_STRONG, 0, last_unlock_releases). Letting
/// go of the last lock releases its reference only with
/// `last_unlock_releases`; without it the object stays held until
/// CoDisconnectObject, or until a later lock's last unlock releases it.
/// Letting go of a lock the object hasn't got returns S_OK and does
/// nothing.
pub fn co_lock_object_external(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[object, lock, last_unlock_releases] = args else {
        unreachable!()
    };
    if object == 0 {
        return Some(E_INVALIDARG);
    }
    let (mut add_ref, mut release) = (false, false);
    if lock != 0 {
        add_ref = super::rpc::lock(cpu, object);
    } else {
        match super::rpc::unlock(cpu, object, last_unlock_releases != 0) {
            super::rpc::Unlock::NotLocked => return Some(S_OK),
            super::rpc::Unlock::Unlocked => {}
            super::rpc::Unlock::Released => release = true,
        }
    }
    let vars = vec![
        calls::LOCK,
        object,
        lock,
        last_unlock_releases,
        add_ref as u32,
        release as u32,
    ];
    calls::start(cpu, vars, L_SCRATCH)
}

/// CoLockObjectExternal's variables: the object, the arguments, and
/// whether COM's reference to the object is added or released.
const L_OBJECT: usize = 1;
const L_LOCK: usize = 2;
const L_LAST: usize = 3;
const L_ADD_REF: usize = 4;
const L_RELEASE: usize = 5;
/// Its scratch space: IID_IExternalConnection and the interface.
const L_IID: u32 = 0;
const L_CONNECTION: u32 = 16;
const L_SCRATCH: u32 = 20;

/// IID_IExternalConnection, {00000019-0000-0000-C000-000000000046}.
const IID_IEXTERNALCONNECTION: Guid = Guid::new(0x19, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
/// IExternalConnection's methods by their places.
const ADD_CONNECTION: u32 = 3;
const RELEASE_CONNECTION: u32 = 4;
const EXTCONN_STRONG: u32 = 1;

/// CoLockObjectExternal's steps: COM's AddRef, the object's
/// IExternalConnection told and released, then COM's Release.
pub fn lock_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let s = t.scratch;
    let object = t.var(L_OBJECT);
    match t.step {
        0 => match super::method(cpu, object, ADD_REF) {
            Some(add_ref) if t.var(L_ADD_REF) != 0 => Next::call(add_ref, &[object], 1),
            _ => Next::call(0, &[], 1),
        },
        1 => {
            let Some(qi) = super::method(cpu, object, QUERY_INTERFACE) else {
                return Next::call(0, &[], 4);
            };
            IID_IEXTERNALCONNECTION.write(cpu, s + L_IID);
            cpu.bus.guest_write_32(s + L_CONNECTION, 0);
            Next::call(qi, &[object, s + L_IID, s + L_CONNECTION], 2)
        }
        2 => {
            let connection = cpu.bus.guest_read_32(s + L_CONNECTION);
            if value & 0x8000_0000 != 0 || connection == 0 {
                return Next::call(0, &[], 4);
            }
            if t.var(L_LOCK) != 0 {
                match super::method(cpu, connection, ADD_CONNECTION) {
                    Some(m) => Next::call(m, &[connection, EXTCONN_STRONG, 0], 3),
                    None => Next::call(0, &[], 3),
                }
            } else {
                let last = t.var(L_LAST);
                match super::method(cpu, connection, RELEASE_CONNECTION) {
                    Some(m) => Next::call(m, &[connection, EXTCONN_STRONG, 0, last], 3),
                    None => Next::call(0, &[], 3),
                }
            }
        }
        3 => {
            let connection = cpu.bus.guest_read_32(s + L_CONNECTION);
            match super::method(cpu, connection, RELEASE) {
                Some(release) => Next::call(release, &[connection], 4),
                None => Next::call(0, &[], 4),
            }
        }
        4 => match super::method(cpu, object, RELEASE) {
            Some(release) if t.var(L_RELEASE) != 0 => Next::call(release, &[object], 5),
            _ => Next::Done(S_OK),
        },
        _ => Next::Done(S_OK),
    }
}

/// Call Release on each of `objects`, then return `value`.
fn release_all(cpu: &mut Cpu, value: u32, objects: impl Iterator<Item = u32>) -> Option<u32> {
    call_each(cpu, value, RELEASE, objects)
}

pub(super) fn call_each(
    cpu: &mut Cpu,
    value: u32,
    method: u32,
    objects: impl Iterator<Item = u32>,
) -> Option<u32> {
    let mut vars = vec![calls::CALL_ALL, value];
    for object in objects {
        if let Some(m) = super::method(cpu, object, method) {
            vars.extend([m, object]);
        }
    }
    if vars.len() == 2 {
        return Some(value);
    }
    calls::start(cpu, vars, 0)
}

/// The string of the registry key `path` under HKEY_CLASSES_ROOT.
pub fn class_value(cpu: &mut Cpu, path: &str) -> Option<String> {
    registry::string_value(cpu, HKEY_CLASSES_ROOT, path, "")
}

fn wide_at(cpu: &mut Cpu, at: u32) -> String {
    let mut text = String::new();
    for i in 0..256u32 {
        let c = cpu.bus.guest_read_16(at + 2 * i);
        if c == 0 {
            break;
        }
        text.push(char::from_u32(c as u32).unwrap_or('?'));
    }
    text
}

/// OleRegGetMiscStatus(clsid, aspect, out): the OLEMISC bits the
/// registry gives the class for the aspect, from
/// HKEY_CLASSES_ROOT\CLSID\{clsid}\MiscStatus, its subkey named by the
/// aspect in decimal taking the place of its own value. Windows 98 SE
/// reads each value as strtol reads text in base 10 (leading spaces, a
/// sign, the digits up to the first other character, clamped to a
/// LONG), so a value that is no number, or none, is 0. The class not
/// registered is REGDB_E_CLASSNOTREG; a class with no MiscStatus key
/// has 0 (fixtures/probe-ole-misc-status).
pub fn ole_reg_get_misc_status(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[clsid, aspect, out] = args else {
        unreachable!()
    };
    if !com::write_out(cpu, out, 0) {
        return Some(E_INVALIDARG);
    }
    let Some(clsid) = Guid::read(cpu, clsid) else {
        return Some(E_INVALIDARG);
    };
    let class = format!("CLSID\\{}", clsid);
    if !registry::key_exists(cpu, HKEY_CLASSES_ROOT, &class) {
        return Some(REGDB_E_CLASSNOTREG);
    }
    let misc = format!("{class}\\MiscStatus");
    if !registry::key_exists(cpu, HKEY_CLASSES_ROOT, &misc) {
        return Some(S_OK);
    }
    let for_aspect = format!("{misc}\\{aspect}");
    let key = if registry::key_exists(cpu, HKEY_CLASSES_ROOT, &for_aspect) {
        for_aspect
    } else {
        misc
    };
    let text = class_value(cpu, &key).unwrap_or_default();
    com::write_out(cpu, out, strtol(&text) as u32);
    Some(S_OK)
}

/// The number at the start of `text` as C's strtol reads it in base 10,
/// clamped to an i32.
pub(super) fn strtol(text: &str) -> i32 {
    let t = text.trim_start_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C']);
    let (negative, digits) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let mut n: i64 = 0;
    for d in digits.bytes().take_while(u8::is_ascii_digit) {
        n = (n * 10 + (d - b'0') as i64).min(1 << 32);
    }
    let n = if negative { -n } else { n };
    n.clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

/// The ProgID's CLSID, as HKEY_CLASSES_ROOT\<ProgID>\CLSID names it.
pub fn prog_id_class(cpu: &mut Cpu, prog_id: &str) -> Option<Guid> {
    Guid::parse(&class_value(cpu, &format!("{}\\CLSID", prog_id))?)
}

/// ProgIDFromCLSID(clsid, out): the class's ProgID in a block of the
/// task allocator.
pub fn prog_id_from_clsid(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [clsid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    if out == 0 {
        return Some(E_INVALIDARG);
    }
    com::write_out(cpu, out, 0);
    let Some(clsid) = Guid::read(cpu, clsid) else {
        return Some(E_INVALIDARG);
    };
    let Some(prog_id) = class_value(cpu, &format!("CLSID\\{}\\ProgID", clsid)) else {
        return Some(REGDB_E_CLASSNOTREG);
    };
    let at = super::task_alloc(cpu, 2 * (prog_id.encode_utf16().count() as u32 + 1));
    if at == 0 {
        return Some(E_OUTOFMEMORY);
    }
    for (i, c) in prog_id.encode_utf16().chain([0]).enumerate() {
        cpu.bus.guest_write_16(at + 2 * i as u32, c);
    }
    com::write_out(cpu, out, at);
    Some(S_OK)
}

/// CLSIDFromProgID(ProgID, out): GUID_NULL and CO_E_CLASSSTRING for a
/// ProgID the registry doesn't have.
pub fn clsid_from_prog_id(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [prog_id, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    if prog_id == 0 || out == 0 || !cpu.bus.guest_probe(out, 16, true) {
        return Some(E_INVALIDARG);
    }
    let prog_id = wide_at(cpu, prog_id);
    match prog_id_class(cpu, &prog_id) {
        Some(clsid) => {
            clsid.write(cpu, out);
            Some(S_OK)
        }
        None => {
            com::GUID_NULL.write(cpu, out);
            Some(CO_E_CLASSSTRING)
        }
    }
}

/// CoGetTreatAsClass(clsid, out): the class the registry's TreatAs
/// names, or S_FALSE and the class itself.
pub fn co_get_treat_as_class(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [clsid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(clsid) = Guid::read(cpu, clsid) else {
        return Some(E_INVALIDARG);
    };
    if !cpu.bus.guest_probe(out, 16, true) {
        return Some(E_INVALIDARG);
    }
    let treat_as = class_value(cpu, &format!("CLSID\\{}\\TreatAs", clsid));
    match treat_as.as_deref().and_then(Guid::parse) {
        Some(other) => {
            other.write(cpu, out);
            Some(S_OK)
        }
        None => {
            clsid.write(cpu, out);
            Some(S_FALSE)
        }
    }
}

/// CoTreatAsClass(old, new): the registry's TreatAs key of `old` names
/// `new` from now on, as Wine's compobj.c sets it. With `new` the same
/// as `old`, the key names the class AutoTreatAs names, or goes when
/// there is none; with GUID_NULL it goes. REGDB_E_CLASSNOTREG when
/// `old` has no key under HKEY_CLASSES_ROOT\CLSID.
pub fn co_treat_as_class(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [old, new] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let (Some(old), Some(new)) = (Guid::read(cpu, old), Guid::read(cpu, new)) else {
        return Some(E_INVALIDARG);
    };
    let path = format!("CLSID\\{}", old);
    let auto = class_value(cpu, &format!("{}\\AutoTreatAs", path));
    let registry = registry::get(cpu);
    let registry::Open::Key(root) = registry.open(HKEY_CLASSES_ROOT, 0) else {
        return Some(REGDB_E_CLASSNOTREG);
    };
    let Some(key) = registry.find(root, &path) else {
        return Some(REGDB_E_CLASSNOTREG);
    };
    let target = if old == new {
        auto.as_deref().and_then(Guid::parse)
    } else if new == com::GUID_NULL {
        None
    } else {
        Some(new)
    };
    match target {
        Some(class) => {
            let (treat_as, _) = registry.create(key, "TreatAs");
            let mut text = crate::dosstr::to_bytes(&class.to_string());
            text.push(0);
            registry.set_value(treat_as, "", registry::REG_SZ, text);
        }
        None => {
            if let Some(treat_as) = registry.child(key, "TreatAs") {
                registry.delete(treat_as);
            }
        }
    }
    Some(S_OK)
}

/// CoRegisterPSClsid(iid, clsid): the thread's apartment uses `clsid`
/// as the proxy/stub class of `iid`.
pub fn co_register_ps_clsid(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [iid, clsid] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let (Some(iid), Some(clsid)) = (Guid::read(cpu, iid), Guid::read(cpu, clsid)) else {
        return Some(E_INVALIDARG);
    };
    if apartment(cpu).is_none() {
        return Some(CO_E_NOTINITIALIZED);
    }
    let tid = current_tid(cpu);
    let classes = &mut com_state(cpu).ps_classes;
    classes.retain(|p| !(p.tid == tid && p.iid == iid.0));
    classes.push(PsClass {
        tid,
        iid: iid.0.to_vec(),
        clsid: clsid.0.to_vec(),
    });
    Some(S_OK)
}

/// CoGetPSClsid(iid, out): the proxy/stub class of `iid`: the one
/// CoRegisterPSClsid set, or the registry's
/// Interface\{iid}\ProxyStubClsid32.
pub fn co_get_ps_clsid(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    if !initialized(cpu) {
        return Some(CO_E_NOTINITIALIZED);
    }
    let Some(iid) = Guid::read(cpu, iid) else {
        return Some(E_INVALIDARG);
    };
    if out == 0 || !cpu.bus.guest_probe(out, 16, true) {
        return Some(E_INVALIDARG);
    }
    let Some(clsid) = ps_clsid(cpu, &iid) else {
        return Some(REGDB_E_IIDNOTREG);
    };
    clsid.write(cpu, out);
    Some(S_OK)
}

/// The proxy/stub class of `iid` for the running thread: the one
/// CoRegisterPSClsid set, or the registry's
/// Interface\{iid}\ProxyStubClsid32.
pub fn ps_clsid(cpu: &mut Cpu, iid: &Guid) -> Option<Guid> {
    let tid = current_tid(cpu);
    let set = com_state(cpu)
        .ps_classes
        .iter()
        .find(|p| p.tid == tid && p.iid == iid.0)
        .and_then(|p| <[u8; 16]>::try_from(p.clsid.as_slice()).ok());
    match set {
        Some(bytes) => Some(Guid(bytes)),
        None => {
            let path = format!("Interface\\{}\\ProxyStubClsid32", iid);
            class_value(cpu, &path).as_deref().and_then(Guid::parse)
        }
    }
}

/// CoRegisterMessageFilter(filter, previous): a single-threaded
/// apartment's filter. The filter isn't called: there are no calls
/// between apartments to filter.
pub fn co_register_message_filter(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [filter, previous] = args[..] else {
        return Some(E_INVALIDARG);
    };
    let Some(a) = apartment(cpu) else {
        return Some(CO_E_NOT_SUPPORTED);
    };
    if a.multithreaded {
        return Some(CO_E_NOT_SUPPORTED);
    }
    let old = std::mem::replace(&mut a.filter, filter);
    if previous != 0 {
        com::write_out(cpu, previous, old);
    }
    Some(S_OK)
}

/// CoRegisterClassObject(clsid, object, context, flags, cookie): COM
/// holds a reference to the object until CoRevokeClassObject or the
/// apartment's end. One registered for CLSCTX_LOCAL_SERVER is there for
/// other processes too, whose calls come to the registering thread's
/// apartment window (rpc.rs).
pub fn co_register_class_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [clsid, object, context, flags, cookie_at] = args[..] else {
        return Some(E_INVALIDARG);
    };
    if object == 0 || cookie_at == 0 {
        return Some(E_INVALIDARG);
    }
    let Some(clsid) = Guid::read(cpu, clsid) else {
        return Some(E_INVALIDARG);
    };
    if !initialized(cpu) {
        return Some(CO_E_NOTINITIALIZED);
    }
    let (tid, pid) = (current_tid(cpu), current_pid(cpu));
    let com = com_state(cpu);
    com.next_cookie += 1;
    let cookie = com.next_cookie;
    com.registered.push(Registered {
        cookie,
        clsid: clsid.0.to_vec(),
        object,
        context,
        tid,
        pid,
        flags: crate::savestate::Since(flags),
        used: crate::savestate::Since(false),
    });
    com::write_out(cpu, cookie_at, cookie);
    if context & CLSCTX_LOCAL_SERVER != 0 {
        super::rpc::class_registered(cpu);
    }
    call_each(cpu, S_OK, ADD_REF, [object].into_iter())
}

/// CoRevokeClassObject(cookie): only from the thread that registered
/// it.
pub fn co_revoke_class_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let cookie = args[0];
    let (tid, pid) = (current_tid(cpu), current_pid(cpu));
    let com = com_state(cpu);
    let Some(i) = com
        .registered
        .iter()
        .position(|r| r.cookie == cookie && r.pid == pid)
    else {
        return Some(E_INVALIDARG);
    };
    if com.registered[i].tid != tid {
        return Some(RPC_E_WRONG_THREAD);
    }
    let gone = com.registered.remove(i);
    // An export of it to other processes takes the registration's
    // reference.
    if super::rpc::class_revoked(cpu, gone.object) {
        return Some(S_OK);
    }
    release_all(cpu, S_OK, [gone.object].into_iter())
}

const REGCLS_MULTIPLEUSE: u32 = 1;
const REGCLS_MULTI_SEPARATE: u32 = 2;
const REGCLS_SUSPENDED: u32 = 4;

/// The class object of `clsid` another process registered for
/// CLSCTX_LOCAL_SERVER that a client of the running process may get:
/// not suspended, and not one for a single use that a client got
/// already.
pub fn local_class(cpu: &mut Cpu, clsid: &Guid) -> Option<super::rpc::Remote> {
    let pid = current_pid(cpu);
    com_state(cpu)
        .registered
        .iter()
        .find(|r| {
            r.clsid == clsid.0
                && r.pid != pid
                && r.context & CLSCTX_LOCAL_SERVER != 0
                && r.flags.0 & REGCLS_SUSPENDED == 0
                && !r.used.0
        })
        .map(|r| super::rpc::Remote {
            pid: r.pid,
            tid: r.tid,
            object: r.object,
        })
}

/// A client got the class object of `clsid` the process `pid`
/// registered: one for a single use is used up.
pub fn class_used(cpu: &mut Cpu, clsid: &Guid, pid: u32) {
    for r in com_state(cpu).registered.iter_mut() {
        if r.clsid == clsid.0
            && r.pid == pid
            && r.flags.0 & (REGCLS_MULTIPLEUSE | REGCLS_MULTI_SEPARATE) == 0
        {
            r.used.0 = true;
        }
    }
}

/// CoAddRefServerProcess(): the process's count of references that keep
/// it running as a server, one more.
pub fn co_add_ref_server_process(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let pid = current_pid(cpu);
    let refs = &mut com_state(cpu).server_refs.0;
    let count = match refs.iter_mut().find(|(p, _)| *p == pid) {
        Some((_, n)) => {
            *n += 1;
            *n
        }
        None => {
            refs.push((pid, 1));
            1
        }
    };
    Some(count)
}

/// CoReleaseServerProcess(): one reference less; with the last, the
/// process's class objects are suspended, as on Windows, so that no
/// client gets one while the server shuts down.
pub fn co_release_server_process(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let pid = current_pid(cpu);
    let com = com_state(cpu);
    let Some((_, n)) = com.server_refs.0.iter_mut().find(|(p, _)| *p == pid) else {
        return Some(0);
    };
    *n = n.saturating_sub(1);
    let count = *n;
    if count == 0 {
        for r in com.registered.iter_mut().filter(|r| r.pid == pid) {
            r.flags.0 |= REGCLS_SUSPENDED;
        }
    }
    Some(count)
}

/// CoResumeClassObjects(): the process's class objects registered with
/// REGCLS_SUSPENDED are there for clients from now on.
pub fn co_resume_class_objects(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let pid = current_pid(cpu);
    for r in com_state(cpu).registered.iter_mut() {
        if r.pid == pid {
            r.flags.0 &= !REGCLS_SUSPENDED;
        }
    }
    Some(S_OK)
}

/// Where a class's objects come from.
pub enum Source {
    /// A class object registered with CoRegisterClassObject.
    Registered(u32),
    /// A class of a built-in DLL (com.rs), by its place.
    Builtin(usize),
    /// A DLL the registry names as the class's in-process server.
    Server,
    /// A class object another process registered, or the program the
    /// registry names as the class's local server (rpc.rs).
    Local,
}

/// Where the objects of `clsid` come from for `context`, for the
/// running thread.
pub fn source(cpu: &mut Cpu, clsid: &Guid, context: u32) -> Option<Source> {
    let (tid, pid) = (current_tid(cpu), current_pid(cpu));
    let found = com_state(cpu).registered.iter().find(|r| {
        r.clsid == clsid.0
            && r.pid == pid
            && ((r.context & context & CLSCTX_INPROC_SERVER != 0 && r.tid == tid)
                || r.context & context & CLSCTX_LOCAL_SERVER != 0)
    });
    if let Some(r) = found {
        return Some(Source::Registered(r.object));
    }
    // A built-in class is an in-process server's: Windows registers the
    // DLL that serves it with an InprocServer32 key and no
    // InprocHandler32, so CLSCTX_INPROC_HANDLER alone doesn't find it.
    // Windows 98 SE gives REGDB_E_CLASSNOTREG for StdPicture so
    // (fixtures/probe-std-objects).
    // DirectPlay 8's NAT helpers are their files' classes, which the
    // registry names (dpnet/nathelp.rs).
    if context & CLSCTX_INPROC_SERVER != 0
        && let Some((index, class)) = com::find_class(clsid)
        && !crate::win32::dpnet::nathelp::is_nat_class(clsid)
        && !served_elsewhere(cpu, clsid, class)
    {
        return Some(Source::Builtin(index));
    }
    if context & CLSCTX_INPROC_SERVER != 0 {
        let path = format!("CLSID\\{}\\InprocServer32", clsid);
        if class_value(cpu, &path).is_some_and(|d| !d.is_empty()) {
            return Some(Source::Server);
        }
    }
    if context & CLSCTX_LOCAL_SERVER != 0 {
        let path = format!("CLSID\\{}\\LocalServer32", clsid);
        if local_class(cpu, clsid).is_some()
            || class_value(cpu, &path).is_some_and(|d| !d.trim().is_empty())
        {
            return Some(Source::Local);
        }
    }
    None
}

/// Whether the registry names another DLL than its built-in one as the
/// in-process server of `class`, which is then made by that DLL, as
/// Windows makes every class. Only the classes `com::yields_to_registry`
/// gives go this way: the others are the built-in DLL's whatever a setup
/// registered (docs/builtin-windows.md, "Runtimes a setup offers").
///
/// Such a class is the registry's too while its DLL isn't a built-in one
/// (`loader::builtin_for`): MSXML.DLL under Windows 95, where a setup's
/// own MSXML.DLL serves it, as on main, or else nothing does.
fn served_elsewhere(cpu: &mut Cpu, clsid: &Guid, class: &com::Class) -> bool {
    if !com::yields_to_registry(class) {
        return false;
    }
    if crate::win32::loader::builtin_for(&cpu.bus, class.dll).is_none() {
        return true;
    }
    let path = format!("CLSID\\{}\\InprocServer32", clsid);
    let Some(server) = class_value(cpu, &path) else {
        return false;
    };
    let file = server.trim().trim_matches('"').rsplit(['\\', '/']).next().unwrap_or_default();
    !file.is_empty() && stubs::find_dll(file) != stubs::find_dll(class.dll)
}

// The task that gets a class object from a registered object or a DLL,
// and for CoCreateInstance makes an object with it.
const G_CREATE: usize = 1;
const G_CLSID: usize = 2;
const G_IID: usize = 3;
const G_OUT: usize = 4;
const G_OUTER: usize = 5;
const G_OBJECT: usize = 6;
const G_RESULT: usize = 7;
/// Its scratch space: the factory, IID_IClassFactory, then a string.
const S_FACTORY: u32 = 0;
const S_IID: u32 = 4;
const S_TEXT: u32 = 20;
pub const CLASS_SCRATCH: u32 = 20 + 264;

/// Start the task: the class object `object` (registered), or else the
/// DLL `server`'s, as `iid` at `out`; with `create`, an object of the
/// class made by it, aggregated by `outer`.
pub fn start_class(
    cpu: &mut Cpu,
    create: bool,
    clsid: u32,
    iid: u32,
    out: u32,
    outer: u32,
    object: u32,
) -> Option<u32> {
    let vars = vec![calls::CLASS, create as u32, clsid, iid, out, outer, object];
    calls::start(cpu, vars, CLASS_SCRATCH)
}

fn put_text(cpu: &mut Cpu, at: u32, text: &str) {
    let mut bytes = crate::dosstr::to_bytes(text);
    bytes.truncate(259);
    bytes.push(0);
    cpu.bus.guest_write_bytes(at, &bytes);
}

/// The class task's steps.
pub fn class_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let create = t.var(G_CREATE) != 0;
    let s = t.scratch;
    // What the class object comes as, and where it goes.
    let (iid, out) = if create {
        (s + S_IID, s + S_FACTORY)
    } else {
        (t.var(G_IID), t.var(G_OUT))
    };
    match t.step {
        0 => {
            IID_ICLASSFACTORY.write(cpu, s + S_IID);
            let object = t.var(G_OBJECT);
            if object != 0 {
                let Some(qi) = super::method(cpu, object, QUERY_INTERFACE) else {
                    return Next::Done(E_INVALIDARG);
                };
                return Next::call(qi, &[object, iid, out], 10);
            }
            let Some(clsid) = Guid::read(cpu, t.var(G_CLSID)) else {
                return Next::Done(E_INVALIDARG);
            };
            let path = format!("CLSID\\{}\\InprocServer32", clsid);
            let Some(dll) = class_value(cpu, &path) else {
                return Next::Done(REGDB_E_CLASSNOTREG);
            };
            put_text(cpu, s + S_TEXT, &dll);
            let load = crate::win32::kernel32::address_of(cpu, "LoadLibraryA");
            Next::call(load, &[s + S_TEXT], 1)
        }
        1 => {
            if value == 0 {
                return Next::Done(CO_E_DLLNOTFOUND);
            }
            put_text(cpu, s + S_TEXT, "DllGetClassObject");
            let find = crate::win32::kernel32::address_of(cpu, "GetProcAddress");
            Next::call(find, &[value, s + S_TEXT], 2)
        }
        2 => {
            if value == 0 {
                return Next::Done(CO_E_ERRORINDLL);
            }
            Next::call(value, &[t.var(G_CLSID), iid, out], 10)
        }
        10 => {
            if !create || value & 0x8000_0000 != 0 {
                return Next::Done(value);
            }
            let factory = cpu.bus.guest_read_32(s + S_FACTORY);
            let Some(method) = super::method(cpu, factory, CREATE_INSTANCE) else {
                return Next::Done(E_INVALIDARG);
            };
            let args = [factory, t.var(G_OUTER), t.var(G_IID), t.var(G_OUT)];
            Next::call(method, &args, 11)
        }
        11 => {
            t.set(G_RESULT, value);
            let factory = cpu.bus.guest_read_32(s + S_FACTORY);
            match super::method(cpu, factory, RELEASE) {
                Some(release) => Next::call(release, &[factory], 12),
                None => Next::Done(value),
            }
        }
        _ => Next::Done(t.var(G_RESULT)),
    }
}

// Marshalling. The data in the stream: "MEOW" (an OBJREF's signature),
// the record's version, the IID, the object and the marshalling flags.
// The object is the id of its export (rpc.rs) in a record of version 2,
// which CoMarshalInterface writes, and the interface pointer itself in
// one of version 1, which a save state can hold.
const RECORD: u32 = 32;
const SIGNATURE: u32 = 0x574F_454D;
const R_VERSION: u32 = 4;
const R_IID: u32 = 8;
const R_POINTER: u32 = 24;
const R_FLAGS: u32 = 28;
const VERSION_POINTER: u32 = 1;
const VERSION_EXPORT: u32 = 2;
const MSHLFLAGS_NORMAL: u32 = 0;
const CO_E_OBJNOTCONNECTED: u32 = 0x8004_01FD;

const M_STREAM: usize = 1;
const M_IID: usize = 2;
const M_OBJECT: usize = 3;
const M_FLAGS: usize = 4;
/// Whether the stream goes back to its start afterwards (for
/// CoMarshalInterThreadInterfaceInStream).
const M_REWIND: usize = 5;
const M_RESULT: usize = 6;
/// The export the record names.
const M_EXPORT: usize = 7;
/// The scratch space: the record, the pointer QueryInterface gives, the
/// proxy/stub factory, the stub it makes and IID_IPSFactoryBuffer.
const S_POINTER: u32 = RECORD;
const S_PS_FACTORY: u32 = RECORD + 4;
const S_STUB: u32 = RECORD + 8;
const S_PS_IID: u32 = RECORD + 12;
pub const MARSHAL_SCRATCH: u32 = RECORD + 28;

pub const IID_IPSFACTORYBUFFER: Guid = Guid::new(
    0xD5F5_69D0,
    0x593B,
    0x101A,
    [0xB5, 0x69, 0x08, 0x00, 0x2B, 0x2D, 0xBF, 0x7A],
);
/// IPSFactoryBuffer::CreateStub's place in its vtable.
const CREATE_STUB: u32 = 4;

/// The object registered in this thread as the class CoRegisterPSClsid
/// set for `iid`, if one is.
fn ps_factory(cpu: &mut Cpu, iid: &Guid) -> Option<u32> {
    let (tid, pid) = (current_tid(cpu), current_pid(cpu));
    let com = com_state(cpu);
    let class = com
        .ps_classes
        .iter()
        .find(|p| p.tid == tid && p.iid == iid.0)?;
    let found = com
        .registered
        .iter()
        .find(|r| r.clsid == class.clsid && r.pid == pid && r.tid == tid)?;
    Some(found.object)
}

/// CoMarshalInterface(stream, iid, object, context, reserved, flags).
pub fn co_marshal_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [stream, iid, object, _, _, flags] = args[..] else {
        return Some(E_INVALIDARG);
    };
    if stream == 0 || object == 0 || Guid::read(cpu, iid).is_none() {
        return Some(E_INVALIDARG);
    }
    let vars = vec![calls::MARSHAL, stream, iid, object, flags, 0];
    calls::start(cpu, vars, MARSHAL_SCRATCH)
}

/// CoMarshalInterThreadInterfaceInStream(iid, object, out): a new
/// stream on global memory with the interface marshalled in it, at its
/// start.
pub fn co_marshal_inter_thread_interface_in_stream(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [iid, object, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    if object == 0 || out == 0 || Guid::read(cpu, iid).is_none() {
        return Some(E_INVALIDARG);
    }
    let made = super::stream::create_stream_on_hglobal(cpu, &[0, 1, out])?;
    if made != S_OK {
        return Some(made);
    }
    let stream = cpu.bus.guest_read_32(out);
    let vars = vec![calls::MARSHAL, stream, iid, object, MSHLFLAGS_NORMAL, 1];
    calls::start(cpu, vars, MARSHAL_SCRATCH)
}

/// The marshalling task's steps.
pub fn marshal_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let s = t.scratch;
    let stream = t.var(M_STREAM);
    match t.step {
        0 => {
            let object = t.var(M_OBJECT);
            let Some(qi) = super::method(cpu, object, QUERY_INTERFACE) else {
                return Next::Done(E_INVALIDARG);
            };
            Next::call(qi, &[object, t.var(M_IID), s + S_POINTER], 1)
        }
        1 => {
            if value & 0x8000_0000 != 0 {
                return Next::Done(value);
            }
            // A proxy/stub class the program registered for the
            // interface makes its stub, which may fail the marshalling.
            let iid = Guid::read(cpu, t.var(M_IID)).unwrap_or_default();
            let Some(factory) = ps_factory(cpu, &iid) else {
                return write_record(cpu, t);
            };
            let Some(qi) = super::method(cpu, factory, QUERY_INTERFACE) else {
                return write_record(cpu, t);
            };
            IID_IPSFACTORYBUFFER.write(cpu, s + S_PS_IID);
            Next::call(qi, &[factory, s + S_PS_IID, s + S_PS_FACTORY], 4)
        }
        4 => {
            let factory = cpu.bus.guest_read_32(s + S_PS_FACTORY);
            if value & 0x8000_0000 != 0 {
                return write_record(cpu, t);
            }
            let Some(create) = super::method(cpu, factory, CREATE_STUB) else {
                return write_record(cpu, t);
            };
            cpu.bus.guest_write_32(s + S_STUB, 0);
            let pointer = cpu.bus.guest_read_32(s + S_POINTER);
            Next::call(create, &[factory, t.var(M_IID), pointer, s + S_STUB], 5)
        }
        5 => {
            t.set(M_RESULT, value);
            let factory = cpu.bus.guest_read_32(s + S_PS_FACTORY);
            match super::method(cpu, factory, RELEASE) {
                Some(release) => Next::call(release, &[factory], 6),
                None => Next::call(0, &[], 6),
            }
        }
        6 => {
            let failed = t.var(M_RESULT) & 0x8000_0000 != 0;
            let object = cpu
                .bus
                .guest_read_32(s + if failed { S_POINTER } else { S_STUB });
            match super::method(cpu, object, RELEASE) {
                Some(release) if object != 0 => Next::call(release, &[object], 7),
                _ => Next::call(0, &[], 7),
            }
        }
        7 => match t.var(M_RESULT) {
            result if result & 0x8000_0000 != 0 => Next::Done(result),
            _ => write_record(cpu, t),
        },
        8 => write_stream(cpu, t),
        2 => {
            if value & 0x8000_0000 != 0 {
                return unexport(cpu, t, value);
            }
            if t.var(M_REWIND) == 0 {
                return Next::Done(value);
            }
            let Some(seek) = super::method(cpu, stream, STREAM_SEEK) else {
                return Next::Done(S_OK);
            };
            // Seek(this, 0 as a LARGE_INTEGER, STREAM_SEEK_SET, NULL).
            Next::call(seek, &[stream, 0, 0, 0, 0], 3)
        }
        9 => Next::Done(t.var(M_RESULT)),
        _ => Next::Done(S_OK),
    }
}

/// Make the marshalling record, which names the export of the pointer
/// QueryInterface gave, then write it to the stream (step 2 next).
fn write_record(cpu: &mut Cpu, t: &mut Task) -> Next {
    let s = t.scratch;
    let iid = Guid::read(cpu, t.var(M_IID)).unwrap_or_default();
    let pointer = cpu.bus.guest_read_32(s + S_POINTER);
    let (id, release) = super::rpc::marshal(cpu, pointer, &iid);
    t.set(M_EXPORT, id);
    cpu.bus.guest_write_32(s, SIGNATURE);
    cpu.bus.guest_write_32(s + R_VERSION, VERSION_EXPORT);
    cpu.bus.guest_write_bytes(s + R_IID, &iid.0);
    cpu.bus.guest_write_32(s + R_POINTER, id);
    cpu.bus.guest_write_32(s + R_FLAGS, t.var(M_FLAGS));
    if release && let Some(method) = super::method(cpu, pointer, RELEASE) {
        return Next::call(method, &[pointer], 8);
    }
    write_stream(cpu, t)
}

/// Write the record made in the scratch space to the stream.
fn write_stream(cpu: &mut Cpu, t: &mut Task) -> Next {
    let stream = t.var(M_STREAM);
    let Some(write) = super::method(cpu, stream, STREAM_WRITE) else {
        return unexport(cpu, t, E_INVALIDARG);
    };
    Next::call(write, &[stream, t.scratch, RECORD, 0], 2)
}

/// The record couldn't be written: the export it names lets go of its
/// reference, and the marshalling fails with `result`.
fn unexport(cpu: &mut Cpu, t: &mut Task, result: u32) -> Next {
    t.set(M_RESULT, result);
    let object = super::rpc::release_marshal(cpu, t.var(M_EXPORT));
    match object.and_then(|o| super::method(cpu, o, RELEASE).map(|m| (m, o))) {
        Some((method, object)) => Next::call(method, &[object], 9),
        None => Next::Done(result),
    }
}

const U_STREAM: usize = 1;
const U_IID: usize = 2;
const U_OUT: usize = 3;
/// What the task does with the data: 0 unmarshal it, 1 release it.
const U_MODE: usize = 4;
/// Whether the stream is released afterwards.
const U_RELEASE_STREAM: usize = 5;
const U_POINTER: usize = 6;
const U_RESULT: usize = 7;
/// Whether the caller's reference to the pointer goes once it has been
/// queried.
const U_DROP: usize = 8;
const MODE_UNMARSHAL: u32 = 0;
const MODE_RELEASE: u32 = 1;
const S_READ: u32 = RECORD;

/// CoUnmarshalInterface(stream, iid, out).
pub fn co_unmarshal_interface(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [stream, iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    if stream == 0 || out == 0 {
        return Some(E_INVALIDARG);
    }
    if !initialized(cpu) {
        return Some(CO_E_NOTINITIALIZED);
    }
    if let Some(loading) = load_proxy_stub(cpu, iid) {
        return loading;
    }
    let vars = vec![calls::UNMARSHAL, stream, iid, out, MODE_UNMARSHAL, 0];
    calls::start(cpu, vars, MARSHAL_SCRATCH)
}

/// Load the program's proxy/stub DLL for the interface at `iid`, if it
/// has one this process hasn't loaded yet; the function then runs
/// again. Without it, another thread's object of a single-threaded
/// apartment would get no proxy and be called in the wrong thread. The
/// interface asked for is the one marshalled, as a rule: one marshalled
/// as another still gets a proxy only if its DLL is loaded.
fn load_proxy_stub(cpu: &mut Cpu, iid: u32) -> Option<Option<u32>> {
    let iid = Guid::read(cpu, iid)?;
    super::rpc::ndr::load(cpu, &[iid])
}

/// CoGetInterfaceAndReleaseStream(stream, iid, out).
pub fn co_get_interface_and_release_stream(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let [stream, iid, out] = args[..] else {
        return Some(E_INVALIDARG);
    };
    if stream == 0 || out == 0 {
        return Some(E_INVALIDARG);
    }
    if let Some(loading) = load_proxy_stub(cpu, iid) {
        return loading;
    }
    let vars = vec![calls::UNMARSHAL, stream, iid, out, MODE_UNMARSHAL, 1];
    calls::start(cpu, vars, MARSHAL_SCRATCH)
}

/// CoReleaseMarshalData(stream): the reference the data holds goes.
pub fn co_release_marshal_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let stream = args[0];
    if stream == 0 {
        return Some(E_INVALIDARG);
    }
    let vars = vec![calls::UNMARSHAL, stream, 0, 0, MODE_RELEASE, 0];
    calls::start(cpu, vars, MARSHAL_SCRATCH)
}

/// The unmarshalling task's steps.
pub fn unmarshal_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    let s = t.scratch;
    let stream = t.var(U_STREAM);
    let release = |cpu: &mut Cpu, object: u32, step: u16| match super::method(cpu, object, RELEASE)
    {
        Some(method) => Next::call(method, &[object], step),
        None => Next::call(0, &[], step),
    };
    // A failure returns `result`. CoGetInterfaceAndReleaseStream
    // releases the stream then too, as Windows does.
    let fail = |cpu: &mut Cpu, t: &mut Task, result: u32| {
        t.set(U_RESULT, result);
        if t.var(U_RELEASE_STREAM) != 0 {
            return release(cpu, stream, 4);
        }
        Next::Done(result)
    };
    match t.step {
        0 => {
            if t.var(U_OUT) != 0 {
                com::write_out(cpu, t.var(U_OUT), 0);
            }
            let Some(read) = super::method(cpu, stream, STREAM_READ) else {
                return fail(cpu, t, E_INVALIDARG);
            };
            cpu.bus.guest_write_32(s + S_READ, 0);
            Next::call(read, &[stream, s, RECORD, s + S_READ], 1)
        }
        1 => {
            let read = cpu.bus.guest_read_32(s + S_READ);
            if value & 0x8000_0000 != 0 || read < RECORD {
                return fail(cpu, t, STG_E_READFAULT);
            }
            if cpu.bus.guest_read_32(s) != SIGNATURE {
                return fail(cpu, t, E_INVALIDARG);
            }
            let version = cpu.bus.guest_read_32(s + R_VERSION);
            let normal = cpu.bus.guest_read_32(s + R_FLAGS) == MSHLFLAGS_NORMAL;
            let mut pointer = cpu.bus.guest_read_32(s + R_POINTER);
            // Normal marshalling is for one unmarshal, which takes the
            // data's reference.
            let mut drop = normal;
            if version == VERSION_EXPORT {
                if t.var(U_MODE) == MODE_RELEASE {
                    t.set(U_RESULT, S_OK);
                    return match super::rpc::release_marshal(cpu, pointer) {
                        Some(object) => release(cpu, object, 4),
                        None => Next::Done(S_OK),
                    };
                }
                // The object itself in its own apartment, else a proxy
                // whose calls go to its thread.
                (pointer, drop) = match super::rpc::unmarshal(cpu, pointer, !normal) {
                    super::rpc::Unmarshalled::Gone => return fail(cpu, t, CO_E_OBJNOTCONNECTED),
                    super::rpc::Unmarshalled::Object(object, drop) => (object, drop),
                    super::rpc::Unmarshalled::Proxy(proxy) => (proxy, true),
                };
            } else if version != VERSION_POINTER {
                return fail(cpu, t, E_INVALIDARG);
            }
            t.set(U_POINTER, pointer);
            t.set(U_DROP, drop as u32);
            if t.var(U_MODE) == MODE_RELEASE {
                t.set(U_RESULT, S_OK);
                return release(cpu, pointer, 4);
            }
            let Some(qi) = super::method(cpu, pointer, QUERY_INTERFACE) else {
                return fail(cpu, t, E_INVALIDARG);
            };
            Next::call(qi, &[pointer, t.var(U_IID), t.var(U_OUT)], 2)
        }
        2 => {
            t.set(U_RESULT, value);
            if t.var(U_DROP) != 0 {
                return release(cpu, t.var(U_POINTER), 3);
            }
            Next::call(0, &[], 3)
        }
        3 => {
            if t.var(U_RELEASE_STREAM) != 0 {
                return release(cpu, stream, 4);
            }
            Next::Done(t.var(U_RESULT))
        }
        _ => Next::Done(t.var(U_RESULT)),
    }
}

const MENU_DESCRIPTOR_SIZE: usize = 52;

/// OleCreateMenuDescriptor(combined menu, group widths): a global block
/// of 52 bytes, as Windows 98 SE makes, for a null or invalid menu too.
/// It is moveable, so that GlobalFlags finds its handle invalid once it
/// is freed, as the probe saw. Keep the menu and its six group widths in
/// the descriptor so they follow the lifetime of the handle. A page of
/// the widths that isn't there runs the call again before any block is
/// made.
pub fn ole_create_menu_descriptor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[menu, widths] = args else { unreachable!() };
    let mut descriptor = [0; MENU_DESCRIPTOR_SIZE];
    descriptor[..4].copy_from_slice(&menu.to_le_bytes());
    for (group, bytes) in descriptor[4..28].as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let width = cpu.bus.guest_read_32(widths.wrapping_add(group as u32 * 4));
        bytes.copy_from_slice(&width.to_le_bytes());
    }
    if cpu.bus.guest_faulted() {
        return None;
    }
    Some(kernel32::global_moveable_of(cpu, &descriptor).unwrap_or(0))
}

/// OleDestroyMenuDescriptor(descriptor) frees a global block. Windows
/// 98 SE also frees caller-allocated blocks with data. An invalid
/// handle or a moveable handle without a block returns E_HANDLE.
pub fn ole_destroy_menu_descriptor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0];
    if kernel32::global_block(cpu, handle).is_none_or(|(address, _)| address == 0) {
        return Some(E_HANDLE);
    }
    Some(if kernel32::global_free(cpu, handle) {
        S_OK
    } else {
        E_HANDLE
    })
}

/// OleSetMenuDescriptor(menu, frame, active, frame object, active
/// object): S_OK; the menu's commands aren't sent to the object.
pub fn ole_set_menu_descriptor(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}

/// CoLoadLibrary(name, auto free): the DLL at the wide path `name`,
/// loaded as LoadLibraryEx(name, NULL, LOAD_WITH_ALTERED_SEARCH_PATH)
/// loads it, so that the DLLs it imports are looked for in its own
/// folder first. Its module handle, or NULL with the error set. As in
/// Wine, `auto free` is ignored: CoFreeUnusedLibraries frees nothing.
pub fn co_load_library(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let flags = crate::win32::loader::LOAD_WITH_ALTERED_SEARCH_PATH;
    crate::win32::kernel32::module::load_library_wide(cpu, args[0], flags)
}

/// CoFreeLibrary(module): frees the DLL as FreeLibrary does. It returns
/// nothing.
pub fn co_free_library(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    crate::win32::kernel32::module::free_library_handle(cpu, args[0])
}

crate::state_fields!(Apartment {
    tid,
    pid,
    count,
    ole,
    multithreaded,
    filter
});
crate::state_fields!(Registered {
    cookie,
    clsid,
    object,
    context,
    tid,
    pid,
    flags,
    used
});
crate::state_fields!(PsClass { tid, iid, clsid });
crate::state_fields!(Com {
    apartments,
    registered,
    next_cookie,
    ps_classes,
    server_refs
});
