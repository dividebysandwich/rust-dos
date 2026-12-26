//! VXDLDR: VxDs that programs load from their files. On Windows 95 and
//! 98, CreateFileA of `\\.\NAME.VXD` (a name with an extension, or a
//! path) loads the VxD in that file and opens it, and CreateFileA of
//! `\\.\NAME` opens a VxD that is loaded already. DeviceIoControl then
//! sends the VxD's control procedure W32_DEVICEIOCONTROL with the
//! request, and CloseHandle sends it DIOC_CLOSEHANDLE; with
//! FILE_FLAG_DELETE_ON_CLOSE, the VxD goes when its last handle closes.
//! Games bring such VxDs of their own: Magic: The Gathering (MicroProse,
//! 1997) times its threads through MPStime.vxd.
//!
//! The file is an LE module of the Windows 386 kind. Its objects go into
//! the system arena, each at a page of its own, with their fixups
//! applied; its first entry is the DDB, which goes into VMM's DDB list,
//! and VXDLDR's DeviceInfo describes it in VXDLDR's list
//! (VXDLDR_GetDeviceList), as for the VxDs the built-in Windows stands
//! for (`system::write_dynamic_vxds`). The VxD's code runs at level 0
//! (`system::enter_vxd`): Sys_Dynamic_Device_Init once it is loaded,
//! W32_DEVICEIOCONTROL with DIOC_OPEN for each open and the program's
//! requests, DIOC_CLOSEHANDLE for each close, and Sys_Dynamic_Device_Exit
//! before it goes. Its calls of VMM's services come through INT 20h,
//! as from any level 0 code (`system::idt`); a service the built-in
//! Windows doesn't have ends the program with its name.
//!
//! While the procedure runs, the program's thread waits in the function
//! that called it, and the steps that go on when it returns are kept in
//! the thread (`Thread::vxd_call`), so that a state saved while it runs
//! goes on.

use super::EAX;
use super::memory::{GRANULARITY, PAGE, SYSTEM, USER, WRITABLE};
use super::object::{self, Kind};
use super::system::{self, ControlRegs};
use crate::cpu::Cpu;
use crate::dpmi::Context;
use crate::savestate::Since;

/// The W32 version whose states have the VxDs programs load: the
/// threads' level 0 calls and run times, and the handles' unloading.
pub const VXD_SAVED: u16 = 141;

/// The system control messages the built-in Windows sends a loaded VxD.
const SYS_DYNAMIC_DEVICE_INIT: u32 = 0x1B;
const SYS_DYNAMIC_DEVICE_EXIT: u32 = 0x1C;
const W32_DEVICEIOCONTROL: u32 = 0x23;
/// W32_DEVICEIOCONTROL's codes for an open and a close.
const DIOC_OPEN: u32 = 0;
const DIOC_CLOSEHANDLE: u32 = 0xFFFF_FFFF;

const TRUE: u32 = 1;
const FALSE: u32 = 0;
const INVALID_HANDLE_VALUE: u32 = 0xFFFF_FFFF;
const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_NOT_SUPPORTED: u32 = 50;

/// Where loaded VxDs go: the system arena past the system block, below
/// the last 4 MB.
const ARENA_END: u32 = 0xFFC0_0000;

/// The DeviceInfo's size before its ObjectInfo array, each ObjectInfo's
/// size, and VXDLDR's type of each of the VxD's objects, which the
/// built-in Windows loads all alike: locked code.
const INFO_SIZE: u32 = 0x30;
const OBJECT_INFO_SIZE: u32 = 0x10;
const OBJECT_LOCKED_CODE: u32 = 0x01;

/// What goes on when a VxD's control procedure returns, the program's
/// thread waiting meanwhile in the function that called it.
#[derive(Clone, Debug, Default)]
pub struct VxdCall {
    /// The program's context in the function, which it goes on in with
    /// the function's value in EAX.
    pub user: Context,
    /// The step that goes on (`STEP_`).
    pub step: u32,
    /// The step's variables: the DDB, the DeviceInfo, the region the
    /// VxD is in, and what the function returns once it is done.
    pub vars: Vec<u32>,
}

crate::state_fields!(VxdCall { user, step, vars });

/// The steps: the VxD's initialization ended (`vars` DDB, DeviceInfo,
/// region, unload), an open ended (DDB, DeviceInfo, region, unload,
/// whether this open loaded it), a request ended, a close ended (DDB,
/// DeviceInfo, region, unload), and the VxD's exit ended (DDB,
/// DeviceInfo, region, the function's value).
const STEP_INIT: u32 = 0;
const STEP_OPEN: u32 = 1;
const STEP_REQUEST: u32 = 2;
const STEP_CLOSE: u32 = 3;
const STEP_EXIT: u32 = 4;

/// A loaded VxD's DeviceInfo fields (system.rs has their layout).
const INFO_COUNT: u32 = 0x04;
const INFO_DDB: u32 = 0x05;
const INFO_NAME: u32 = 0x0B;
const INFO_OBJECTS: u32 = 0x17;

/// What CreateFileA of a VxD's name did: the handle or the error, or the
/// VxD's code runs and the call ends when it returns.
pub enum Opened {
    Done(Result<u32, u32>),
    Running,
}

/// CreateFileA of `\\.\` followed by `vxd`, a name with an extension or
/// a path: load the VxD from its file, unless one of its name is loaded
/// already, and open it. `unload` is FILE_FLAG_DELETE_ON_CLOSE. None if
/// `vxd` names no file, which is ERROR_FILE_NOT_FOUND.
pub fn open_file(cpu: &mut Cpu, vxd: &str, unload: bool) -> Opened {
    let Some(path) = super::kernel32::search_file(cpu, vxd) else {
        return Opened::Done(Err(ERROR_FILE_NOT_FOUND));
    };
    let bytes = match super::kernel32::files::read_whole(cpu, &path) {
        Ok(bytes) => bytes,
        Err(_) => return Opened::Done(Err(ERROR_FILE_NOT_FOUND)),
    };
    let image = match Image::parse(&bytes) {
        Ok(image) => image,
        Err(why) => {
            cpu.bus
                .log_string(&format!("[W32] VXDLDR: {path} isn't a VxD it loads: {why}"));
            return Opened::Done(Err(ERROR_FILE_NOT_FOUND));
        }
    };
    let name = image.ddb_name();
    let ddb = system::ddb_named(cpu, &name);
    if ddb != 0 {
        return open_loaded(cpu, ddb, unload);
    }
    let module = path.rsplit('\\').next().unwrap_or(&path).to_string();
    let Some((region, ddb, info)) = load(cpu, &image, &module) else {
        cpu.bus
            .log_string(&format!("[W32] VXDLDR: no room for {module}"));
        return Opened::Done(Err(ERROR_FILE_NOT_FOUND));
    };
    cpu.bus.log_string(&format!(
        "[W32] VXDLDR: loaded {module} at {region:08X}, DDB {ddb:08X}"
    ));
    let regs = ControlRegs {
        eax: SYS_DYNAMIC_DEVICE_INIT,
        ebx: system::vm_handle(cpu),
        ..ControlRegs::default()
    };
    let vars = vec![ddb, info, region, unload as u32];
    if call(cpu, ddb, regs, &[], STEP_INIT, vars) {
        Opened::Running
    } else {
        unload_now(cpu, ddb, info, region);
        Opened::Done(Err(ERROR_FILE_NOT_FOUND))
    }
}

/// CreateFileA of `\\.\` followed by `name`, a name without an
/// extension: a VxD of that name that a program loaded, opened; None if
/// there is none.
pub fn open_named(cpu: &mut Cpu, name: &str, unload: bool) -> Option<Opened> {
    let ddb = loaded_ddb(cpu, &ddb_name(name))?;
    Some(open_loaded(cpu, ddb, unload))
}

/// Open the loaded VxD of the DDB `ddb`: DIOC_OPEN.
fn open_loaded(cpu: &mut Cpu, ddb: u32, unload: bool) -> Opened {
    let Some((info, region)) = info_of(cpu, ddb) else {
        // A VxD the built-in Windows stands for, which it sends nothing.
        return Opened::Done(Err(ERROR_NOT_SUPPORTED));
    };
    start_open(cpu, ddb, info, region, unload, false)
}

/// Send the VxD of `ddb` DIOC_OPEN.
fn start_open(
    cpu: &mut Cpu,
    ddb: u32,
    info: u32,
    region: u32,
    unload: bool,
    loaded: bool,
) -> Opened {
    let (regs, params) = request(cpu, ddb, DIOC_OPEN, 0, [0; 4], 0);
    let vars = vec![ddb, info, region, unload as u32, loaded as u32];
    if call(cpu, ddb, regs, &params, STEP_OPEN, vars) {
        Opened::Running
    } else {
        Opened::Done(Err(ERROR_NOT_SUPPORTED))
    }
}

/// DeviceIoControl on the handle `handle` of the loaded VxD `name`:
/// W32_DEVICEIOCONTROL with the request's `code` and buffers (`buffers`:
/// in, in size, out, out size) and the count's place `returned`. None
/// while the VxD's code runs; else the function's value, the VxD being
/// gone.
pub fn request_of(
    cpu: &mut Cpu,
    handle: u32,
    name: &str,
    code: u32,
    buffers: [u32; 4],
    returned: u32,
) -> Option<u32> {
    let Some(ddb) = loaded_ddb(cpu, &ddb_name(name)) else {
        super::set_last_error(cpu, ERROR_NOT_SUPPORTED);
        return Some(FALSE);
    };
    let (regs, params) = request(cpu, ddb, code, handle, buffers, returned);
    if call(cpu, ddb, regs, &params, STEP_REQUEST, Vec::new()) {
        None
    } else {
        super::set_last_error(cpu, ERROR_NOT_SUPPORTED);
        Some(FALSE)
    }
}

/// CloseHandle of the last handle of a VxD a program loaded, `name`,
/// whose handle `handle` closed already: DIOC_CLOSEHANDLE, then the
/// VxD's exit if `unload` and no other open has it. None while the
/// VxD's code runs, else TRUE.
pub fn close(cpu: &mut Cpu, handle: u32, name: &str, unload: bool) -> Option<u32> {
    let Some(ddb) = loaded_ddb(cpu, &ddb_name(name)) else {
        return Some(TRUE);
    };
    let Some((info, region)) = info_of(cpu, ddb) else {
        return Some(TRUE);
    };
    let (regs, params) = request(cpu, ddb, DIOC_CLOSEHANDLE, handle, [0; 4], 0);
    let vars = vec![ddb, info, region, unload as u32];
    if call(cpu, ddb, regs, &params, STEP_CLOSE, vars) {
        None
    } else {
        Some(TRUE)
    }
}

/// Whether `name`, a VxD handle's, is that of a VxD a program loaded.
pub fn is_loaded(cpu: &mut Cpu, name: &str) -> bool {
    loaded_ddb(cpu, &ddb_name(name)).is_some()
}

/// The registers and the DIOCParams of W32_DEVICEIOCONTROL with `code`
/// for the handle `handle`: Internal1 (the client registers, which
/// `enter_vxd` fills), the VM, Internal2 (the DDB), the code, the
/// buffers, the count's place, no OVERLAPPED, the handle and the
/// process. The VxD gets the code in ECX, the DDB in EBX, the handle in
/// EDX and the DIOCParams in ESI.
fn request(
    cpu: &mut Cpu,
    ddb: u32,
    code: u32,
    handle: u32,
    buffers: [u32; 4],
    returned: u32,
) -> (ControlRegs, [u32; 13]) {
    let regs = ControlRegs {
        eax: W32_DEVICEIOCONTROL,
        ebx: ddb,
        ecx: code,
        edx: handle,
        ..ControlRegs::default()
    };
    let [input, in_size, output, out_size] = buffers;
    // DeviceIoControl without a place for the count: the VxD writes it
    // to the dword after the DIOCParams, not to address 0. Where
    // Windows 98 puts it then hasn't been probed. Magic: The Gathering
    // passes none.
    let returned = if returned == 0 {
        system::control_data() + 4 * 12
    } else {
        returned
    };
    let params = [
        system::client_regs(),
        system::vm_handle(cpu),
        ddb,
        code,
        input,
        in_size,
        output,
        out_size,
        returned,
        0,
        handle,
        0,
        0,
    ];
    (regs, params)
}

/// Call the control procedure of the DDB `ddb` with `regs` and `params`,
/// `step` going on when it returns. False if it can't be called (a state
/// saved before VMM's code had the return).
fn call(
    cpu: &mut Cpu,
    ddb: u32,
    regs: ControlRegs,
    params: &[u32],
    step: u32,
    vars: Vec<u32>,
) -> bool {
    let control = cpu.bus.guest_read_32(ddb + system::DDB_CONTROL_PROC_AT);
    let (eip, esp) = super::call::here(cpu);
    let mut user = Context::of(cpu);
    user.eip = eip;
    user.gpr[super::ESP] = esp;
    if !system::enter_vxd(cpu, control, regs, params, &user) {
        return false;
    }
    if let Some(thread) = super::process(cpu).current_thread_mut() {
        *thread.vxd_call = Some(VxdCall { user, step, vars });
    }
    true
}

/// A VxD's control procedure that `call` called returned with the
/// registers of `ctx`: the step that waited goes on.
pub fn returned(cpu: &mut Cpu, ctx: Context) {
    let call = super::process(cpu)
        .current_thread_mut()
        .and_then(|t| t.vxd_call.take());
    let Some(call) = call else {
        super::fatal(cpu, "a VxD's return that nothing called", Some(&ctx));
        return;
    };
    let eax = ctx.gpr[EAX];
    let carry = ctx.eflags & 1 != 0;
    let var = |i: usize| call.vars.get(i).copied().unwrap_or(0);
    let user = call.user;
    // The program's context first: the steps' errors go to its thread.
    system::enter_user(cpu, &user);
    match call.step {
        STEP_INIT => {
            let (ddb, info, region, unload) = (var(0), var(1), var(2), var(3) != 0);
            if carry {
                cpu.bus
                    .log_string("[W32] VXDLDR: the VxD's initialization failed");
                unload_now(cpu, ddb, info, region);
                fail_open(cpu, ERROR_FILE_NOT_FOUND);
                return;
            }
            let flags = cpu.bus.guest_read_16(ddb + system::DDB_FLAGS_AT);
            cpu.bus
                .guest_write_16(ddb + system::DDB_FLAGS_AT, flags | system::DDB_STARTED);
            match start_open(cpu, ddb, info, region, unload, true) {
                Opened::Running => {}
                Opened::Done(_) => fail_open(cpu, ERROR_NOT_SUPPORTED),
            }
        }
        STEP_OPEN => {
            let (ddb, info, region, unload, loaded) =
                (var(0), var(1), var(2), var(3) != 0, var(4) != 0);
            if eax != 0 {
                // The VxD doesn't take Win32 opens.
                if loaded && count(cpu, info) == 0 {
                    exit(
                        cpu,
                        ddb,
                        info,
                        region,
                        INVALID_HANDLE_VALUE,
                        ERROR_NOT_SUPPORTED,
                    );
                } else {
                    fail_open(cpu, ERROR_NOT_SUPPORTED);
                }
                return;
            }
            let n = count(cpu, info);
            cpu.bus
                .guest_write_8(info + INFO_COUNT, n.saturating_add(1));
            let name = name_of(cpu, ddb);
            let handle = object::create(
                cpu,
                Kind::Vxd {
                    name,
                    unload: Since(unload),
                },
                None,
            );
            finish(cpu, &user, handle);
        }
        STEP_REQUEST => {
            if eax == 0 {
                finish(cpu, &user, TRUE);
            } else {
                super::set_last_error(cpu, eax);
                finish(cpu, &user, FALSE);
            }
        }
        STEP_CLOSE => {
            let (ddb, info, region, unload) = (var(0), var(1), var(2), var(3) != 0);
            let n = count(cpu, info).saturating_sub(1);
            cpu.bus.guest_write_8(info + INFO_COUNT, n);
            if unload && n == 0 {
                exit(cpu, ddb, info, region, TRUE, 0);
            } else {
                finish(cpu, &user, TRUE);
            }
        }
        STEP_EXIT => {
            let (ddb, info, region, value, error) = (var(0), var(1), var(2), var(3), var(4));
            unload_now(cpu, ddb, info, region);
            if error != 0 {
                super::set_last_error(cpu, error);
            }
            finish(cpu, &user, value);
        }
        _ => super::fatal(cpu, "a VxD's return to an unknown step", Some(&ctx)),
    }
}

/// The function that called the VxD returns `value` to the program,
/// in its context `user`, which the processor has.
fn finish(cpu: &mut Cpu, user: &Context, value: u32) {
    super::call::finish(cpu, (user.eip, user.gpr[super::ESP]), value);
}

/// CreateFileA fails with `error`.
fn fail_open(cpu: &mut Cpu, error: u32) {
    super::set_last_error(cpu, error);
    let eip = cpu.eip();
    let esp = cpu.esp();
    super::call::finish(cpu, (eip, esp), INVALID_HANDLE_VALUE);
}

/// Send the VxD Sys_Dynamic_Device_Exit, then unload it; the function
/// returns `value`, with the last error `error` unless it is 0.
fn exit(cpu: &mut Cpu, ddb: u32, info: u32, region: u32, value: u32, error: u32) {
    let regs = ControlRegs {
        eax: SYS_DYNAMIC_DEVICE_EXIT,
        ebx: system::vm_handle(cpu),
        ..ControlRegs::default()
    };
    let vars = vec![ddb, info, region, value, error];
    if !call(cpu, ddb, regs, &[], STEP_EXIT, vars) {
        unload_now(cpu, ddb, info, region);
        if error != 0 {
            super::set_last_error(cpu, error);
        }
        let (eip, esp) = (cpu.eip(), cpu.esp());
        super::call::finish(cpu, (eip, esp), value);
    }
}

/// The open count in the DeviceInfo at `info`.
fn count(cpu: &mut Cpu, info: u32) -> u8 {
    cpu.bus.guest_read_8(info + INFO_COUNT)
}

/// The DDB's name, without the spaces it is padded with.
fn name_of(cpu: &mut Cpu, ddb: u32) -> String {
    let mut bytes = [0u8; 8];
    cpu.bus
        .guest_read_bytes(ddb + system::DDB_NAME_AT, &mut bytes);
    String::from_utf8_lossy(&bytes).trim_end().to_string()
}

/// `name` as a DDB has it: in capitals, padded with spaces to 8 bytes.
fn ddb_name(name: &str) -> [u8; 8] {
    let mut bytes = [b' '; 8];
    for (b, c) in bytes.iter_mut().zip(name.bytes()) {
        *b = c.to_ascii_uppercase();
    }
    bytes
}

/// The DDB of the VxD named `name` that a program loaded, if there is
/// one: a DDB in VMM's list with a DeviceInfo of this loader's.
fn loaded_ddb(cpu: &mut Cpu, name: &[u8; 8]) -> Option<u32> {
    let ddb = system::ddb_named(cpu, name);
    (ddb != 0 && info_of(cpu, ddb).is_some()).then_some(ddb)
}

/// The DeviceInfo of the VxD a program loaded with the DDB `ddb`, and
/// the region it is in (its first object's address), from VXDLDR's
/// list. None for a DDB of no VxD this loader loaded.
fn info_of(cpu: &mut Cpu, ddb: u32) -> Option<(u32, u32)> {
    let mut info = cpu.bus.guest_read_32(system::DEVICE_LIST_AT);
    for _ in 0..1024 {
        if info == 0 {
            return None;
        }
        if cpu.bus.guest_read_32(info + INFO_DDB) == ddb {
            let objects = cpu.bus.guest_read_32(info + INFO_OBJECTS);
            if objects == 0 {
                return None;
            }
            let region = cpu.bus.guest_read_32(objects);
            // The VxDs the built-in Windows stands for are in the system
            // block, below the arena's part for loaded ones.
            return (region >= arena_start()).then_some((info, region));
        }
        info = cpu.bus.guest_read_32(info);
    }
    None
}

/// Where the loaded VxDs' part of the system arena starts: past the
/// system block.
fn arena_start() -> u32 {
    (SYSTEM + system::SYSTEM_BLOCK_PAGES * PAGE).next_multiple_of(GRANULARITY)
}

/// The part of the system arena that level 0 code's memory comes from:
/// the loaded VxDs and VMM's heap (`vmmheap`).
pub(super) fn arena() -> (u32, u32) {
    (arena_start(), ARENA_END)
}

/// Put `image` in the system arena and link it in, for the module named
/// `module`: its region, DDB and DeviceInfo.
fn load(cpu: &mut Cpu, image: &Image, module: &str) -> Option<(u32, u32, u32)> {
    let starts = image.object_starts();
    let objects_len = image.layout_len();
    let name: Vec<u8> = module.bytes().chain(std::iter::once(0)).collect();
    let info_len = INFO_SIZE + OBJECT_INFO_SIZE * image.objects.len() as u32 + name.len() as u32;
    let len = objects_len + info_len.next_multiple_of(PAGE);
    let region = super::with_process(cpu, |p, bus| {
        let memory = &mut p.memory;
        let region = memory.reserve(None, len, arena_start(), ARENA_END)?;
        if memory.commit(bus, region, len, USER | WRITABLE).is_none() {
            memory.release_region(bus, region);
            return None;
        }
        Some(region)
    })?;
    let bytes = image.relocated(region);
    cpu.bus.guest_write_bytes(region, &bytes);
    let ddb = region + starts[image.ddb.0] + image.ddb.1;
    let info = region + objects_len;
    // The DeviceInfo, the newest at the head of VXDLDR's list.
    let head = cpu.bus.guest_read_32(system::DEVICE_LIST_AT);
    let objects = info + INFO_SIZE;
    let name_at = objects + OBJECT_INFO_SIZE * image.objects.len() as u32;
    let bus = &mut cpu.bus;
    bus.guest_write_32(info, head);
    bus.guest_write_8(info + INFO_COUNT, 0);
    bus.guest_write_32(info + INFO_DDB, ddb);
    let id = bus.guest_read_16(ddb + system::DDB_DEVICE_ID_AT);
    bus.guest_write_16(info + 0x09, id);
    bus.guest_write_32(info + INFO_NAME, name_at);
    bus.guest_write_32(info + 0x0F, system::DEVICE_INFO_SIGNATURE_VALUE);
    bus.guest_write_32(info + 0x13, image.objects.len() as u32);
    bus.guest_write_32(info + INFO_OBJECTS, objects);
    for (i, object) in image.objects.iter().enumerate() {
        let at = objects + OBJECT_INFO_SIZE * i as u32;
        bus.guest_write_32(at, region + starts[i]);
        bus.guest_write_32(at + 4, object.size);
        bus.guest_write_32(at + 8, OBJECT_LOCKED_CODE);
        bus.guest_write_32(at + 12, 0);
    }
    bus.guest_write_bytes(name_at, &name);
    bus.guest_write_32(system::DEVICE_LIST_AT, info);
    let flags = bus.guest_read_16(ddb + system::DDB_FLAGS_AT);
    bus.guest_write_16(ddb + system::DDB_FLAGS_AT, flags | system::DDB_LOADED);
    system::link_ddb(cpu, ddb);
    Some((region, ddb, info))
}

/// Take the VxD of `ddb`, `info` and `region` out of the lists, and give
/// its memory back.
fn unload_now(cpu: &mut Cpu, ddb: u32, info: u32, region: u32) {
    system::unlink_ddb(cpu, ddb);
    // Out of VXDLDR's list.
    let next = cpu.bus.guest_read_32(info);
    let mut at = system::DEVICE_LIST_AT;
    for _ in 0..1024 {
        let here = cpu.bus.guest_read_32(at);
        if here == 0 {
            break;
        }
        if here == info {
            cpu.bus.guest_write_32(at, next);
            break;
        }
        at = here;
    }
    let name = name_of(cpu, ddb);
    super::with_process(cpu, |p, bus| p.memory.release_region(bus, region));
    cpu.bus
        .log_string(&format!("[W32] VXDLDR: unloaded {name}"));
}

/// The running thread's level 0 handle, which Get_Cur_Thread_Handle
/// gives: its TIB's address, unique among the threads (0 if none runs).
pub fn thread_handle(cpu: &mut Cpu) -> u32 {
    super::process(cpu).current_thread().map_or(0, |t| t.tib)
}

/// The milliseconds of emulated time the thread with the level 0 handle
/// `handle` has run, which _GetThreadExecTime gives: 0 for a handle of
/// no thread.
pub fn thread_exec_time(cpu: &mut Cpu, handle: u32) -> u32 {
    super::thread::charge(cpu);
    super::process(cpu)
        .threads
        .iter()
        .find(|t| t.tib == handle && handle != 0)
        .map_or(0, |t| (*t.run_micros / 1000) as u32)
}

/// An LE module's object: its size in memory and its bytes, as the file
/// has them (zeros past them).
struct Object {
    size: u32,
    bytes: Vec<u8>,
}

/// A fixup: in object `object` at `offset`, of `kind` (the source type),
/// to object `target` at `target_offset`.
struct Fixup {
    object: usize,
    offset: i64,
    kind: u8,
    target: usize,
    target_offset: u32,
}

/// An LE VxD read from its file.
struct Image {
    objects: Vec<Object>,
    fixups: Vec<Fixup>,
    /// The DDB's object and offset: the module's first entry.
    ddb: (usize, u32),
}

/// The LE header's fields, as offsets from its start.
const LE_OS: usize = 0x0A;
const LE_PAGES: usize = 0x14;
const LE_PAGE_SIZE: usize = 0x28;
const LE_LAST_PAGE: usize = 0x2C;
const LE_OBJECTS: usize = 0x40;
const LE_OBJECT_COUNT: usize = 0x44;
const LE_PAGE_MAP: usize = 0x48;
const LE_ENTRIES: usize = 0x5C;
const LE_FIXUP_PAGES: usize = 0x68;
const LE_FIXUP_RECORDS: usize = 0x6C;
const LE_DATA_PAGES: usize = 0x80;
/// The LE's operating system: Windows 386, VxDs'.
const OS_WIN386: u16 = 4;

/// The fixups' source types this loader applies: a 16-bit offset, a
/// 16:32 pointer, a 32-bit offset and a 32-bit offset relative to the
/// end of its place.
const SOURCE_OFFSET16: u8 = 0x05;
const SOURCE_POINTER48: u8 = 0x06;
const SOURCE_OFFSET32: u8 = 0x07;
const SOURCE_RELATIVE32: u8 = 0x08;

impl Image {
    fn parse(file: &[u8]) -> Result<Image, String> {
        let u8_at = |at: usize| file.get(at).copied().ok_or("the file ends early");
        let u16_at = |at: usize| -> Result<u16, &str> {
            Ok(u16::from_le_bytes([u8_at(at)?, u8_at(at + 1)?]))
        };
        let u32_at = |at: usize| -> Result<u32, &str> {
            Ok(u32::from_le_bytes([
                u8_at(at)?,
                u8_at(at + 1)?,
                u8_at(at + 2)?,
                u8_at(at + 3)?,
            ]))
        };
        if file.get(..2) != Some(b"MZ") {
            return Err("no MZ header".into());
        }
        let le = u32_at(0x3C)? as usize;
        if file.get(le..le + 2) != Some(b"LE") {
            return Err("no LE header".into());
        }
        if u16_at(le + LE_OS)? != OS_WIN386 {
            return Err("not a Windows 386 module".into());
        }
        let pages = u32_at(le + LE_PAGES)?;
        let page_size = u32_at(le + LE_PAGE_SIZE)? as usize;
        let last_page = u32_at(le + LE_LAST_PAGE)? as usize;
        let object_table = le + u32_at(le + LE_OBJECTS)? as usize;
        let object_count = u32_at(le + LE_OBJECT_COUNT)? as usize;
        let page_map = le + u32_at(le + LE_PAGE_MAP)? as usize;
        let entries = le + u32_at(le + LE_ENTRIES)? as usize;
        let fixup_pages = le + u32_at(le + LE_FIXUP_PAGES)? as usize;
        let fixup_records = le + u32_at(le + LE_FIXUP_RECORDS)? as usize;
        let data_pages = u32_at(le + LE_DATA_PAGES)? as usize;
        if page_size == 0 || page_size > PAGE as usize || object_count == 0 || object_count > 64 {
            return Err("a page size or object count it doesn't take".into());
        }
        let mut objects = Vec::with_capacity(object_count);
        let mut fixups = Vec::new();
        for o in 0..object_count {
            let at = object_table + 24 * o;
            let size = u32_at(at)?;
            let first = u32_at(at + 12)?;
            let count = u32_at(at + 16)?;
            if size > 0x100_0000
                || count as usize * page_size
                    > size.next_multiple_of(page_size as u32) as usize + page_size
            {
                return Err(format!("object {} is too large", o + 1));
            }
            let mut bytes = vec![0u8; size as usize];
            for i in 0..count {
                // The logical page's entry: its page in the file (24 bits,
                // the high byte first) and its type.
                let logical = first
                    .checked_add(i)
                    .and_then(|n| n.checked_sub(1))
                    .ok_or("a page map index out of range")?;
                let entry = page_map + 4 * logical as usize;
                let page = (u8_at(entry)? as u32) << 16
                    | (u8_at(entry + 1)? as u32) << 8
                    | u8_at(entry + 2)? as u32;
                let kind = u8_at(entry + 3)?;
                let start = i as usize * page_size;
                if kind == 0 && page != 0 {
                    let len = if page == pages { last_page } else { page_size };
                    let from = data_pages + (page as usize - 1) * page_size;
                    let data = file
                        .get(from..from + len)
                        .ok_or("a page past the file's end")?;
                    let end = (start + len).min(bytes.len());
                    if start < end {
                        bytes[start..end].copy_from_slice(&data[..end - start]);
                    }
                } else if kind != 0 && kind != 2 && kind != 3 {
                    return Err(format!("a page of type {kind} (iterated)"));
                }
                // This page's fixups.
                let from = fixup_records + u32_at(fixup_pages + 4 * logical as usize)? as usize;
                let to = fixup_records + u32_at(fixup_pages + 4 * logical as usize + 4)? as usize;
                parse_fixups(file, from, to, o, start, &mut fixups)?;
            }
            objects.push(Object { size, bytes });
        }
        // The first entry, the DDB.
        if u8_at(entries)? == 0 {
            return Err("no entries".into());
        }
        let ddb = match u8_at(entries + 1)? {
            3 => {
                let object = u16_at(entries + 2)? as usize;
                (object, u32_at(entries + 5)?)
            }
            1 => {
                let object = u16_at(entries + 2)? as usize;
                (object, u16_at(entries + 5)? as u32)
            }
            kind => return Err(format!("a first entry of type {kind}")),
        };
        let ddb = (ddb.0.checked_sub(1).ok_or("an entry in object 0")?, ddb.1);
        let in_object = objects
            .get(ddb.0)
            .is_some_and(|o| ddb.1 as u64 + 0x50 <= o.size as u64);
        if !in_object {
            return Err("the DDB is outside its object".into());
        }
        for f in &fixups {
            if f.target >= objects.len() {
                return Err("a fixup to an object there isn't".into());
            }
        }
        Ok(Image {
            objects,
            fixups,
            ddb,
        })
    }

    /// The DDB's name, as its 8 bytes are.
    fn ddb_name(&self) -> [u8; 8] {
        let o = &self.objects[self.ddb.0];
        let at = self.ddb.1 as usize + system::DDB_NAME_AT as usize;
        let mut name = [b' '; 8];
        name.copy_from_slice(&o.bytes[at..at + 8]);
        name
    }

    /// Where each object starts, from the module's start: one after
    /// another, each at a page.
    fn object_starts(&self) -> Vec<u32> {
        let mut at = 0;
        self.objects
            .iter()
            .map(|o| {
                let start = at;
                at += o.size.max(1).next_multiple_of(PAGE);
                start
            })
            .collect()
    }

    /// The objects' length, each at a page.
    fn layout_len(&self) -> u32 {
        self.objects
            .iter()
            .map(|o| o.size.max(1).next_multiple_of(PAGE))
            .sum()
    }

    /// The objects' bytes as they go at `base`, with the fixups applied.
    fn relocated(&self, base: u32) -> Vec<u8> {
        let starts = self.object_starts();
        let mut bytes = vec![0u8; self.layout_len() as usize];
        for (o, start) in self.objects.iter().zip(&starts) {
            let start = *start as usize;
            bytes[start..start + o.bytes.len()].copy_from_slice(&o.bytes);
        }
        for f in &self.fixups {
            let target = base
                .wrapping_add(starts[f.target])
                .wrapping_add(f.target_offset);
            let place = starts[f.object] as i64 + f.offset;
            let size = self.objects[f.object].size as i64;
            let (value, len): (Vec<u8>, usize) = match f.kind {
                SOURCE_OFFSET32 => (target.to_le_bytes().to_vec(), 4),
                SOURCE_RELATIVE32 => {
                    let end = base.wrapping_add(place as u32).wrapping_add(4);
                    (target.wrapping_sub(end).to_le_bytes().to_vec(), 4)
                }
                SOURCE_OFFSET16 => ((target as u16).to_le_bytes().to_vec(), 2),
                _ => {
                    let mut v = target.to_le_bytes().to_vec();
                    v.extend_from_slice(&0x28u16.to_le_bytes());
                    (v, 6)
                }
            };
            // A fixup that runs over its page writes all its bytes; one
            // outside its object writes those inside.
            for (i, b) in value.iter().enumerate().take(len) {
                let at = place + i as i64;
                if (0..size).contains(&(at - starts[f.object] as i64)) {
                    bytes[at as usize] = *b;
                }
            }
        }
        bytes
    }
}

/// The fixup records of one page, at `from..to` in `file`, for object
/// `object`'s page at `page_start`: the internal references of the
/// source types this loader applies.
fn parse_fixups(
    file: &[u8],
    from: usize,
    to: usize,
    object: usize,
    page_start: usize,
    out: &mut Vec<Fixup>,
) -> Result<(), String> {
    let byte = |at: usize| -> Result<u8, String> {
        file.get(at)
            .copied()
            .ok_or_else(|| "a fixup past the file's end".to_string())
    };
    let word =
        |at: usize| -> Result<u16, String> { Ok(u16::from_le_bytes([byte(at)?, byte(at + 1)?])) };
    let dword = |at: usize| -> Result<u32, String> {
        Ok(u32::from_le_bytes([
            byte(at)?,
            byte(at + 1)?,
            byte(at + 2)?,
            byte(at + 3)?,
        ]))
    };
    let mut at = from;
    while at < to {
        let source = byte(at)?;
        let flags = byte(at + 1)?;
        at += 2;
        let kind = source & 0x0F;
        if !matches!(
            kind,
            SOURCE_OFFSET16 | SOURCE_POINTER48 | SOURCE_OFFSET32 | SOURCE_RELATIVE32
        ) {
            return Err(format!("a fixup of source type {kind:02X}h"));
        }
        // Target types 1 and 2 are imports, 3 an entry of the module.
        if flags & 0x03 != 0 {
            return Err("a fixup to an import or an entry".into());
        }
        // An additive value follows the target, which this loader would
        // read as the next record; a 16:16 alias needs a selector.
        if flags & 0x04 != 0 || source & 0x10 != 0 {
            return Err("an additive fixup or one to an alias".into());
        }
        let list = source & 0x20 != 0;
        let (count, single) = if list {
            let n = byte(at)?;
            at += 1;
            (n as usize, 0)
        } else {
            let offset = word(at)? as i16;
            at += 2;
            (1, offset)
        };
        let target = if flags & 0x40 != 0 {
            let t = word(at)? as usize;
            at += 2;
            t
        } else {
            let t = byte(at)? as usize;
            at += 1;
            t
        };
        let target_offset = if flags & 0x10 != 0 {
            let t = dword(at)?;
            at += 4;
            t
        } else {
            let t = word(at)? as u32;
            at += 2;
            t
        };
        let target = target.checked_sub(1).ok_or("a fixup to object 0")?;
        let offsets: Vec<i16> = if list {
            let mut v = Vec::with_capacity(count);
            for _ in 0..count {
                v.push(word(at)? as i16);
                at += 2;
            }
            v
        } else {
            vec![single]
        };
        for offset in offsets {
            out.push(Fixup {
                object,
                offset: page_start as i64 + offset as i64,
                kind,
                target,
                target_offset,
            });
        }
    }
    Ok(())
}
