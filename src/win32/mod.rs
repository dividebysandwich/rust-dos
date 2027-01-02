//! The built-in Windows: Win32 programs (PE files) run without a copy of
//! Windows, on the built-in DOS, as they did on Windows 95's. See
//! docs/builtin-windows-architecture.md for how it is built.
//!
//! When DOS loads a program that is a PE file and `builtin_windows` is on,
//! the DOS stub doesn't run: the program starts at a trap in the ROM
//! (`START`), which makes its process (loader.rs). That takes a block of
//! extended memory for the process's pages, tables and page tables, maps
//! the built-in DLLs and the program where Windows 95 has them, and goes on
//! in protected mode at level 3 at the program's entry point (system.rs).
//! The DLLs' functions are stubs of a service trap (`FE 3E`, then the
//! function's 24-bit id) that land in Rust (stubs.rs, kernel32.rs).
//! ExitProcess goes back to real mode and ends the DOS process with INT 21h
//! AH=4Ch, so the shell or the program that started it goes on.

pub(crate) mod advapi32;
pub(crate) mod boot;
mod cabinet;
pub(crate) mod call;
mod cd_pregap;
pub(crate) mod com;
mod comctl32;
mod comdlg32;
pub(crate) use comdlg32::set_extended_error as set_comdlg_error;
pub(crate) mod convert;
mod ctl3d32;
mod d3d8;
mod d3d9;
mod d3drm;
mod d3dxof;
mod dciman32;
mod ddraw;
/// The lines of the probe of the lights before Direct3D 7, which a
/// ToadForce's tests of its host light too.
#[cfg(test)]
pub(crate) use ddraw::d3d::old_light::tests as old_light_probe;
mod dxdiagn;
pub use ddraw::is_lost_cache;
pub(crate) use ddraw::display::{
    begin_win16_dispdib, end_win16_dispdib, end_win16_vga, take_vdd as take_win16_vga,
    win16_dispdib_owner,
};
pub(crate) use screen::depth_bpp;
mod dinput;
pub(crate) mod directories;
mod directx_files;
pub mod dll_files;
mod forwarders;
mod dmusic;
pub(crate) mod dosvm;
mod dplayx;
mod dpnet;
mod dshow;
mod dsound;
mod explorer;
mod iexplore;
pub mod gdi32;
mod glu32;
mod glide;
pub(crate) mod heap;
pub mod identity;
mod imagehlp;
mod iphlpapi;
mod imm32;
pub(crate) mod inf;
pub(crate) mod kernel32;
mod launcher;
pub(crate) mod loader;
mod lz32;
pub(crate) mod mapping;
pub(crate) mod memory;
pub mod memory_hint;
mod mpr;
mod msacm32;
mod msimg32;
mod mfc42;
mod msvcrt;
mod msxml;
mod netapi32;
pub mod nls;
mod ntdll;
pub(crate) mod object;
#[cfg(test)]
mod ordinals;
#[cfg(test)]
pub(crate) mod test_machine;
pub(crate) mod ole32;
pub(crate) mod oleaut32;
mod oledlg;
mod olepro32;
pub(crate) mod olesvr32;
pub(crate) mod opengl32;
mod pace;
mod pif;
mod advpack;
pub(crate) mod realmode;
mod rasapi32;
mod regedit;
mod regsvr32;
pub(crate) mod registry;
pub(crate) mod riched32;
mod rpcrt4;
mod rundll32;
mod start;
mod screen;
pub(crate) mod seh;
mod setupapi;
mod shdocvw;
mod shell32;
pub use shell32::installed;
mod shfolder;
pub mod shims;
mod shlwapi;
mod streamci;
pub mod snapshot;
pub(crate) mod stub_tables;
pub(crate) mod stubs;
pub(crate) mod system;
mod system_imports;
mod tapi32;
mod task;
pub(crate) mod thread;
pub use thread::times as thread_times;
pub mod trace;
pub mod trace3d;
mod urlmon;
pub mod user32;
pub mod version;
mod verdll;
pub(crate) use verdll::ver_find_file16;
mod vmm;
mod vmmheap;
mod vxdldr;
pub(crate) mod vfw;
mod wing32;
pub(crate) use wing32::{
    create_halftone_palette16 as wing_create_halftone_palette, dib_section_bits,
    info_header as wing_info_header, mend_wing_blocks, stretch_blt as wing_stretch_blt,
};
mod wininet;
pub(crate) mod winmm;
mod winspool;
mod wintrust;
mod wnaspi32;
mod wow32;
mod ws2_32;
mod wsock32;

#[doc(hidden)]
pub use heap::{ChurnBench as HeapChurnBench, churn_bench as heap_churn_bench};
#[doc(hidden)]
pub use heap::churn_bench_run as heap_churn_bench_run;
#[doc(hidden)]
pub use d3d8::draw::{DeclVerticesBench, decl_vertices_bench, decl_vertices_bench_run};
#[doc(hidden)]
pub use gdi32::draw::{FilmBlitBench, film_blit_bench, film_blit_bench_run};
#[doc(hidden)]
pub use gdi32::draw::{SpriteBlitBench, sprite_blit_bench, sprite_blit_bench_run};
#[doc(hidden)]
pub use msvcrt::cxx::{CastBench, cast_bench, cast_bench_run};
pub use memory::{
    Kept, PageFileStatus, PagedRange, PagingCounts, page_file_status, paging_counts,
};
pub use snapshot::snapshot;
pub use stubs::function_name;

/// Handlers for functions of the built-in DLL `$dll` that aren't written
/// yet, each calling `not_written` with its name and the value it fails
/// with from guest code: `handler: "Name" => failed`.
macro_rules! not_written_handlers {
    ($dll:expr; $($handler:ident: $name:literal => $failed:expr),* $(,)?) => {
        $(
            fn $handler(cpu: &mut crate::cpu::Cpu, _: &[u32]) -> Option<u32> {
                crate::win32::not_written(cpu, $dll, $name, $failed)
            }
        )*
    };
}
pub(crate) use not_written_handlers;

/// `State` for an enum whose variants have named fields (or `{}`), as the
/// variant's place in the list and then its fields.
macro_rules! state_variants {
    ($t:ident { $($v:ident { $($f:ident),* $(,)? }),* $(,)? }) => {
        impl crate::savestate::State for $t {
            #[allow(unused_assignments)]
            fn save(&self, w: &mut crate::savestate::Writer) {
                let mut index = 0u8;
                $(
                    if let $t::$v { $($f),* } = self {
                        crate::savestate::State::save(&index, w);
                        $( crate::savestate::State::save($f, w); )*
                        return;
                    }
                    index += 1;
                )*
            }
            #[allow(unused_assignments)]
            fn load(&mut self, r: &mut crate::savestate::Reader) -> crate::savestate::Result<()> {
                let mut tag = 0u8;
                crate::savestate::State::load(&mut tag, r)?;
                let mut index = 0u8;
                $(
                    if tag == index {
                        $(
                            let mut $f = Default::default();
                            crate::savestate::State::load(&mut $f, r)?;
                        )*
                        *self = $t::$v { $($f),* };
                        return Ok(());
                    }
                    index += 1;
                )*
                Err(crate::savestate::StateError::Invalid(format!(
                    "a {} it doesn't know",
                    stringify!($t)
                )))
            }
        }
    };
}
pub(crate) use state_variants;

use crate::cpu::{Cpu, CpuState, Seg};
// A processor context, as the DPMI host keeps its clients'.
use crate::dpmi::Context;
use memory::Memory;

/// The service trap's second byte: `FE 3E b0 b1 b2`, the trap's id in
/// the three bytes after it, low byte first.
pub const TRAP: u8 = 0x3E;
/// The bytes a trap takes.
pub const TRAP_LEN: u32 = 5;

/// The bytes of the trap with id `id`.
pub const fn trap(id: u32) -> [u8; TRAP_LEN as usize] {
    [0xFE, TRAP, id as u8, (id >> 8) as u8, (id >> 16) as u8]
}

/// The id in a trap's last three bytes.
pub const fn trap_id(bytes: [u8; 3]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0])
}

/// The ROM's part (offsets in segment F000): the start of a process, the
/// return of real-mode code the system called (realmode.rs), the end of
/// a process (INT 21h AH=4Ch), the Win16 tasks' real-mode callbacks
/// (win16/dpmi.rs), DOS's EXEC of a DOS program a Windows program
/// started (dosvm.rs), the loop of a DOS process that waits for a console
/// program (dosvm/children.rs) and the IDT's 256 traps, each a trap. They end
/// where the virtual-8086 monitor's part of the ROM starts.
pub(crate) const ROM_SEG: u16 = 0xF000;
const ROM_BASE: usize = 0xF0000;
const START: u16 = 0x3800;
const REAL_RETURN: u16 = 0x3808;
const EXIT: u16 = 0x3810;
pub(crate) const CALLBACKS: u16 = 0x3820;
pub(crate) const CALLBACK_SLOTS: usize = 32;
const DOS_EXEC: u16 = 0x38D0;
const DOS_WAIT: u16 = 0x38E0;
const IDT_TRAPS: u16 = 0x3B00;
const ROM_PART_END: u16 = 0x4000;

// Each part ends before the next starts.
const _: () = {
    let len = TRAP_LEN as u16;
    assert!(START + len <= REAL_RETURN);
    assert!(REAL_RETURN + len <= EXIT);
    // INT 21h, JMP back to it.
    assert!(EXIT + 4 <= CALLBACKS);
    assert!(CALLBACKS + len * CALLBACK_SLOTS as u16 <= DOS_EXEC);
    // INT 21h, then the trap.
    assert!(DOS_EXEC + 2 + len <= DOS_WAIT);
    // The trap, then a JMP back to it.
    assert!(DOS_WAIT + len + 2 <= IDT_TRAPS);
    assert!(IDT_TRAPS + len * 256 <= ROM_PART_END);
    assert!(ROM_BASE + ROM_PART_END as usize <= crate::v86mon::GDT as usize);
};

/// The traps' ids, 24 bits, each kind in a range of its own. The
/// built-in DLLs' functions come first: the DLL's place in `stubs::DLLS`
/// above `API_BITS` bits of the function's place in its table
/// (`stubs::id`), for up to `MAX_DLLS` DLLs of `MAX_APIS` functions. The
/// 16-bit system modules number their functions in this range too, apart
/// from the DLLs' (`service`). Then the stubs of functions the DLLs don't
/// have yet, from `FIRST_MISSING`, at most `MAX_MISSING` in a process.
/// Then the system's, in the ROM, from `FIRST_SYSTEM`: the kind in the
/// second byte, the IDT's vector or the callback's slot in the low one.
pub(crate) const API_BITS: u32 = 12;
pub(crate) const MAX_APIS: usize = 1 << API_BITS;
pub(crate) const MAX_DLLS: usize = 256;
const FIRST_MISSING: u32 = 0x10_0000;
/// The ids from `FIRST_MISSING` on kept for the stubs of missing
/// functions: more than a process takes (`MAX_MISSING`), so that it can
/// take more without moving the system's.
const MISSING_IDS: u32 = 0x10_0000;
const MAX_MISSING: u32 = 0x1000;
const FIRST_SYSTEM: u32 = 0xF0_0000;
/// The bits of a system trap's id that say its kind.
const SYSTEM_KIND: u32 = !0xFF;
const ID_IDT: u32 = FIRST_SYSTEM | 0x100;
const ID_REAL_RETURN: u32 = FIRST_SYSTEM | 0x200;
const ID_START: u32 = FIRST_SYSTEM | 0x300;
/// The callbacks' traps, the slot in the low byte.
const ID_CALLBACK: u32 = FIRST_SYSTEM | 0x400;
const ID_DOS_WAIT: u32 = FIRST_SYSTEM | 0x500;
/// The last of the system's ids there is now.
const LAST_SYSTEM: u32 = ID_DOS_WAIT;
/// The largest id a trap's three bytes hold.
const MAX_ID: u32 = 0xFF_FFFF;

// The ranges follow each other without overlapping, and every id fits
// in a trap's three bytes.
const _: () = {
    assert!(((MAX_DLLS << API_BITS) as u32) <= FIRST_MISSING);
    assert!(MAX_MISSING <= MISSING_IDS);
    assert!(FIRST_MISSING + MISSING_IDS <= FIRST_SYSTEM);
    assert!(ID_IDT > FIRST_SYSTEM && LAST_SYSTEM <= MAX_ID);
    assert!(CALLBACK_SLOTS <= 0x100);
};

/// The range of ids the trap with id `id` is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IdRange {
    /// A built-in DLL's function, or a 16-bit system module's.
    Function,
    /// The stub of a function a built-in DLL doesn't have, by its place
    /// among the process's.
    Missing(u32),
    /// The system's, in the ROM.
    System,
    /// None of them.
    Unused,
}

/// The places of the ids that can trap, for counts of calls by id in an
/// array (`profile::Counters::win32`): the built-in DLLs' functions and
/// the 16-bit modules', then the missing functions' stubs, then the
/// system's traps, then one place for every other id.
fn count_places() -> [usize; 3] {
    let functions = (stubs::DLLS.len() << API_BITS).max(1 << 16);
    let missing = functions + MAX_MISSING as usize;
    [functions, missing, missing + (LAST_SYSTEM - FIRST_SYSTEM) as usize + 1]
}

/// How many places `count_slot` gives.
pub fn count_slots() -> usize {
    count_places()[2] + 1
}

/// The place of the id `id` among `count_slots`.
pub fn count_slot(id: u32) -> usize {
    let [functions, missing, system] = count_places();
    match id_range(id) {
        IdRange::Function if (id as usize) < functions => id as usize,
        IdRange::Missing(i) if i < MAX_MISSING => functions + i as usize,
        IdRange::System if id <= LAST_SYSTEM => missing + (id - FIRST_SYSTEM) as usize,
        _ => system,
    }
}

/// The id whose place among `count_slots` is `slot`, or None for the
/// place of the other ids.
pub fn count_id(slot: usize) -> Option<u32> {
    let [functions, missing, system] = count_places();
    match slot {
        _ if slot < functions => Some(slot as u32),
        _ if slot < missing => Some(FIRST_MISSING + (slot - functions) as u32),
        _ if slot < system => Some(FIRST_SYSTEM + (slot - missing) as u32),
        _ => None,
    }
}

/// The range of ids `id` is in.
pub(crate) const fn id_range(id: u32) -> IdRange {
    if id < FIRST_MISSING {
        IdRange::Function
    } else if id < FIRST_MISSING + MISSING_IDS {
        IdRange::Missing(id - FIRST_MISSING)
    } else if id >= FIRST_SYSTEM && id <= MAX_ID {
        IdRange::System
    } else {
        IdRange::Unused
    }
}

/// The indexes of the general registers in `Context::gpr`.
const EAX: usize = 0;
const ECX: usize = 1;
const EDX: usize = 2;
const EBX: usize = 3;
const ESP: usize = 4;
const ESI: usize = 6;
const EDI: usize = 7;

/// What a call of a function the built-in DLLs lack fails with.
const ERROR_CALL_NOT_IMPLEMENTED: u32 = 120;

/// The exit code of a program that ended because of an error.
const FAILED: u32 = 0xFF;

/// A module in the process: the program or a DLL.
#[derive(Clone, Debug, Default)]
pub struct Module {
    pub name: String,
    pub base: u32,
    pub size: u32,
    /// Its entry point (DllMain), or 0 for the program's and the
    /// built-in DLLs', which have none to call.
    pub entry: u32,
    /// Its file's DOS path, as GetModuleFileNameA gives it.
    pub path: String,
    /// How many LoadLibrary calls and DLLs that import from it hold it
    /// (not counted for the modules that stay while the program runs).
    pub refs: u32,
    /// What it is (loader.rs: `BUILTIN`, `STATIC` and the others).
    pub flags: u32,
    /// The modules it imports from, each holding a reference of its own.
    pub deps: Vec<u32>,
}

/// A running Win32 program.
#[derive(Clone, Debug, Default)]
pub struct Process {
    /// Its id, and its object, which it holds while it runs.
    pub(crate) id: u32,
    object: u32,
    /// Its file's name, and its path as DOS has it.
    name: String,
    path: String,
    pub(crate) memory: Memory,
    /// The system block's physical address (system.rs).
    pub(crate) system: u32,
    pub(crate) modules: Vec<Module>,
    pub(crate) image_base: u32,
    /// The physical pages of the built-in DLLs' stubs: the traps there are
    /// theirs.
    pub(crate) stub_pages: Vec<u32>,
    /// The functions of the stubs that end the program, and where those
    /// are.
    missing: Vec<(String, String)>,
    missing_base: u32,
    /// Its handles, and those of standard input, output and error.
    handles: object::Handles,
    std: [u32; 3],
    /// The console object this process holds while attached.
    console: crate::savestate::Since<{ kernel32::console::TITLE_SAVED }, Option<u32>>,
    console_initialized: crate::savestate::Since<{ kernel32::console::TITLE_SAVED }, bool>,
    /// The caller's title, also used if the program later calls AllocConsole.
    console_startup_title:
        crate::savestate::Since<{ kernel32::console::TITLE_SAVED }, Option<Vec<u8>>>,
    /// A shared console takes its new title when this process first runs.
    pending_console_title:
        crate::savestate::Since<{ kernel32::console::TITLE_SAVED }, Option<Vec<u8>>>,
    /// When the desktop comes on the screen for it if it has shown no
    /// window (`show_desktop_for`), in emulated microseconds; 0 for a
    /// console program, and in a state from before DESKTOP_SAVED.
    desktop_at: crate::savestate::Since<DESKTOP_SAVED, u64>,
    /// Its threads, and which of them runs, if the process does.
    pub(crate) threads: Vec<thread::Thread>,
    current: Option<usize>,
    /// The top of the idle loop's stack.
    idle_stack: u32,
    /// The running thread's last error in a state saved before its TIB
    /// held it (`thread::TIB_98`), which the load puts there.
    older_last_error: crate::savestate::Lost<{ thread::TIB_98 }, u32>,
    /// The running thread's TIB, kept in its entry while another runs.
    tib: u32,
    pub(crate) command_line: u32,
    /// The program's TLS template, which each thread gets a copy of.
    tls_template: Vec<u8>,
    /// The filter SetUnhandledExceptionFilter set, or 0.
    exception_filter: u32,
    /// The stack the program's header asks for, which threads get.
    stack_reserve: u32,
    /// The PE's default commit and the process's suspended fibers.
    fiber_commit: crate::savestate::Since<216, u32>,
    fibers: crate::savestate::Since<
        216,
        std::collections::BTreeMap<u32, kernel32::fibers::Suspended>,
    >,
    /// TLS slots in use, a bit each.
    tls_used: u128,
    /// The environment, as "NAME=value" strings: DOS's when it started.
    pub(crate) environment: Vec<String>,
    /// The process heap (GetProcessHeap).
    heap: heap::Heap,
    /// The heaps HeapCreate made, and the handles of GlobalAlloc's and
    /// LocalAlloc's moveable blocks.
    heaps: Vec<heap::Heap>,
    moveables: Vec<heap::Moveable>,
    /// The STARTUPINFO its parent gave, which GetStartupInfoA returns:
    /// empty for the process DOS started.
    startup: Vec<u8>,
    /// Its priority class, which only GetPriorityClass reads, and its
    /// error mode, which only SetErrorMode does.
    priority_class: u32,
    error_mode: u32,
    /// Whether SetFileApisToOEM was called (and SetFileApisToANSI not
    /// since), which only AreFileApisANSI reads: the file functions take
    /// every name as ANSI. A save state doesn't keep it.
    pub(crate) file_apis_oem: bool,
    /// Whether its SHFOLDER.DLL is newer than Windows 98 SE's, decided at
    /// its first SHGetFolderPath call (shfolder.rs). A save state doesn't
    /// keep it.
    pub(crate) shfolder_newer: Option<bool>,
    /// What it gets for a first pregap that a CD image lacks, decided at
    /// its first command to such a disc (cd_pregap.rs). A save state
    /// doesn't keep it: the program's file says it again.
    cd_pregap: Option<cd_pregap::Reader>,
    /// The version of Windows its header says it was made for, as
    /// major << 16 | minor.
    subsystem_version: u32,

    /// The static TLS of the DLLs that came with the program: each one's
    /// slot and template, which each thread gets a copy of.
    dll_tls: Vec<(u32, Vec<u8>)>,
    /// Whether ExitProcess is ending it, telling the DLLs.
    exiting: bool,
    /// While the outermost FreeLibrary's chain of DllMain calls runs, the
    /// modules whose last reference went, which it detaches and unmaps
    /// (kernel32/module.rs): Wine's `free_lib_count` above 0. A chain
    /// that stopped in a DllMain leaves them to the next FreeLibrary.
    unloading: crate::savestate::Since<{ kernel32::module::UNLOADING_SAVED }, Option<Vec<u32>>>,
    /// The compressed files LZInit opened (kernel32/lz.rs).
    lz_files: Vec<kernel32::lz::LzFile>,
    /// The object of its input idle event, which a program that isn't a
    /// console one has: a manual-reset event USER32 signals the first
    /// time one of its threads looks for input with none there, which
    /// WaitForInputIdle and WinExec wait for, as in Wine.
    idle_event: Option<u32>,
    /// Its IMAGEHLP options, and its AVI files and DrawDib handles.
    imagehlp: imagehlp::State,
    vfw: vfw::State,
    /// The process that started it with CreateProcessA or WinExec, or 0
    /// for the one DOS started.
    pub(crate) parent: u32,
    /// The system's heap in the shared arena (`Heap::create_shared`),
    /// once a critical section needs it.
    system_heap: heap::SystemHeap,
    /// Its current drive and directories while another program's are
    /// DOS's (directories.rs): None while they are DOS's.
    directories: crate::savestate::Since<
        { directories::DIRECTORIES_SAVED },
        Option<directories::Directories>,
    >,
    /// Its images of built-in DLLs made from an older table, which keep
    /// its order, and which the addresses Rust works out for it follow. A
    /// load works them out again (`stub_tables::mend`).
    pub(crate) older_images: Vec<stub_tables::OlderImage>,
    /// The behaviours of an older Windows it gets instead of Windows
    /// 98's, which a game fix or the `windows_shims` setting gives it as it
    /// starts (shims).
    pub(crate) shims: crate::savestate::Since<{ shims::SHIMS_SAVED }, shims::Shims>,
    /// Its view of Windows 3.1's GDI heap, with the shim that keeps one
    /// (shims/win31/gdi_heap.rs).
    pub(crate) gdi_heap: crate::savestate::Since<
        { shims::win31::gdi_heap::GDI_HEAP_SAVED },
        shims::win31::gdi_heap::GdiHeapView,
    >,
    /// Its local atom table (AddAtomA and the others).
    pub(crate) atoms:
        crate::savestate::Since<{ kernel32::atom::LOCAL_SAVED }, kernel32::atom::Table>,
    /// Its OLE 1 servers and their documents (OLESVR32.DLL).
    pub(crate) olesvr: crate::savestate::Since<{ olesvr32::SAVED }, olesvr32::Servers>,
    /// The answer buffer in states that kept one per process.
    pub(crate) winsock_block: crate::savestate::Since<{ wsock32::BLOCK_SAVED }, Option<u32>>,
    pub(crate) winsock_startups: crate::savestate::Since<{ wsock32::STARTUP_SAVED }, u32>,
    d3dxof: crate::savestate::Since<{ d3dxof::SAVED }, d3dxof::State>,
    /// What its Retained Mode objects hold (D3DRM.DLL).
    d3drm: crate::savestate::Since<{ d3drm::scene::SAVED }, d3drm::scene::State>,
    /// Its XML documents and their nodes' objects (MSXML.DLL).
    msxml: crate::savestate::Since<{ msxml::SAVED }, msxml::State>,
    /// The process's WebBrowser ActiveX controls (shdocvw/mod.rs).
    shdocvw: crate::savestate::Since<{ shdocvw::SAVED }, shdocvw::State>,
    /// What it set up with CTL3D32.DLL.
    ctl3d: crate::savestate::Since<{ ctl3d32::SAVED }, ctl3d32::State>,
    /// Its open INF files and file queues (setupapi.rs).
    setupapi: crate::savestate::Since<{ setupapi::SAVED }, setupapi::State>,
    /// The game fix whose code a copy protection decrypts after the program
    /// starts (`game_fixes::Kind::Win32ProgramAfterDecrypt`), until it is
    /// applied or given up (`decrypted_fix_call`): None for every other
    /// process, which is all that each call of the built-in DLLs looks at.
    /// A save state doesn't keep it. The protection decrypts the code in
    /// the program's first moments, before its own code makes its first
    /// call, so only a state saved in those moments could hold it, and a
    /// state loaded from then runs the game unpatched until it starts
    /// again, as a state saved before any fix applies does. One saved after
    /// the patch has it in the process's memory.
    pub(crate) decrypted_fix: Option<DecryptedFix>,
}

/// A game fix of `game_fixes::Kind::Win32ProgramAfterDecrypt` that waits
/// for its process's code (`Process::decrypted_fix`).
#[derive(Clone, Debug)]
pub(crate) struct DecryptedFix {
    /// The fix's name (`game_fixes::by_name`).
    name: &'static str,
    /// The linear addresses of the image's section that holds the fix's
    /// code: the calls made from there are checked.
    section: std::ops::Range<u32>,
    /// How many more checks fail before the fix gives up.
    checks_left: u32,
}

impl Process {
    pub fn current_thread(&self) -> Option<&thread::Thread> {
        self.threads.get(self.current?)
    }

    pub fn current_thread_mut(&mut self) -> Option<&mut thread::Thread> {
        self.threads.get_mut(self.current?)
    }

    /// The DLLs whose entry points learn of threads that start and end,
    /// as (base, entry point), in the order they were loaded in.
    fn entry_points(&self) -> Vec<(u32, u32)> {
        let flags = loader::ATTACHED | loader::NO_THREAD_CALLS;
        self.modules
            .iter()
            .filter(|m| m.entry != 0 && m.flags & flags == loader::ATTACHED)
            .map(|m| (m.base, m.entry))
            .collect()
    }

    /// The base of the module `name`, ".DLL" added to a name without an
    /// extension, known by its file name: of two modules of that name
    /// (loaded from two folders), the one loaded last, as on Windows 95.
    /// Modules mapped as data aren't found.
    fn module(&self, name: &str) -> Option<u32> {
        let file = loader::module_file_name(name);
        self.modules
            .iter()
            .rev()
            .find(|m| m.name.eq_ignore_ascii_case(&file) && m.flags & loader::DATAFILE == 0)
            .map(|m| m.base)
    }

    /// The base of the module `name` names, as GetModuleHandleA finds
    /// it: for a path, the module loaded from that file (".DLL" added to
    /// a name without an extension, `loader::module_path`), and
    /// otherwise, or when no module was loaded from it, the module of
    /// that file name (`module`). Modules mapped as data aren't found.
    fn module_named(&self, disk: &crate::disk::DiskController, name: &str) -> Option<u32> {
        let at_path = || {
            let path = loader::module_path(disk, name)?;
            let key = disk.file_key(&path);
            self.modules
                .iter()
                .rev()
                .filter(|m| m.flags & loader::DATAFILE == 0)
                .find(|m| loader::same_file(disk, &path, key, &m.path))
                .map(|m| m.base)
        };
        let has_path = name.contains(['\\', '/', ':']);
        has_path
            .then(at_path)
            .flatten()
            .or_else(|| self.module(name))
    }

    /// `size` bytes of the system's heap (`system_heap`), made the first
    /// time one is needed: where Windows 98 keeps what KERNEL32 makes for
    /// the process, such as the objects of critical sections and the code
    /// of Universal Thunks. None when it is full.
    pub(crate) fn system_alloc(&mut self, bus: &mut crate::bus::Bus, size: u32) -> Option<u32> {
        if self.system_heap.is_none() {
            *self.system_heap = heap::Heap::create_shared(&mut self.memory, heap::SYSTEM_HEAP_SIZE);
        }
        self.system_heap.as_mut()?.alloc(&mut self.memory, bus, size)
    }

    /// The block `system_alloc` gave at `at` is free again.
    pub(crate) fn system_free(&mut self, bus: &mut crate::bus::Bus, at: u32) {
        if let Some(heap) = self.system_heap.as_mut() {
            heap.free(&self.memory, bus, at);
        }
    }
}

/// Counts of the work on the path of the calls of built-in functions
/// (`stubs::call`) since the emulator started, for `/api/stats`.
#[derive(Clone, Copy, Debug, Default)]
pub struct CallCounts {
    /// The calls made while there were file mappings, and the sweeps of
    /// the mappings after them (`kernel32::sweep_mappings`).
    pub with_mappings: u64,
    pub mapping_sweeps: u64,
    /// The calls whose line the trace may write, and those of them whose
    /// return address was read on its own, apart from their arguments.
    pub traced: u64,
    pub caller_reads: u64,
    /// The asynchronous reads of the keyboard and the mouse
    /// (GetAsyncKeyState, GetCursorPos), and those of them that read the
    /// devices first (`user32::input::poll`).
    pub device_reads: u64,
    pub device_polls: u64,
}

/// The built-in Windows's state.
#[derive(Debug, Default)]
pub struct Win32 {
    /// Whether PE programs run (the `builtin_windows` setting); off, their
    /// DOS stub runs as on DOS.
    pub enabled: bool,
    /// Whether it starts on demand (`builtin_windows=auto`): until DOS
    /// loads a Windows program, and again once its programs have ended, the
    /// machine is plain DOS, with no files of its in `C:\WINDOWS`
    /// (`shown`).
    pub on_demand: bool,
    /// The host folder of DLLs programs may load as guest code (the
    /// `windows_dll_folder` setting), and the built-in DLLs its DLLs
    /// replace (`windows_replaced_dlls`, lowercase names without ".dll").
    pub guest_dlls: Option<std::path::PathBuf>,
    pub guest_replace: Vec<String>,
    /// The version of Windows it is (the `windows_version` setting), and
    /// the version the running processes see, which is the setting's
    /// when the first of them started (version.rs).
    pub version: version::WindowsVersion,
    os: version::WindowsVersion,
    /// The depth of the desktop (the `windows_color_depth` setting), and
    /// the depth the running processes have, the setting's when the first
    /// of them started. Display Properties changes both
    /// (`sysparams::set_desktop_depth`), ChangeDisplaySettings the second
    /// (`screen::set_desktop_mode_for`).
    pub depth: crate::config::DesktopDepth,
    /// Whether the frontend's `windows_color_depth` setting is Display
    /// Properties' pick (`hardware::take_depth_pick`), which settings
    /// put back keep (`hardware::keep_depth_pick`) until the depth is
    /// set again.
    pub depth_picked: bool,
    /// The most the page file holds, for a test in which the memory runs
    /// out; None for what it always has (`memory::PAGE_FILE_BYTES`).
    pub page_file_bytes: Option<u32>,
    /// The pages read back lately, for the hint that the programs use
    /// more memory than the machine has.
    paging_hint: memory_hint::Paging,
    desktop_depth: crate::config::DesktopDepth,
    /// The desktop's own depth while the processes run: the setting's
    /// when the first of them started, or the one Display Properties
    /// set. ChangeDisplaySettings leaves it, and gives it back to
    /// `desktop_depth` when its program ends (`screen::own_bpp`). Saved,
    /// as the setting can change during the run and on a state's load;
    /// an older state's is its `desktop_depth` (`version::loaded`).
    own_depth: crate::savestate::Since<{ version::OWN_DEPTH_SAVED }, crate::config::DesktopDepth>,
    /// The desktop's own size (the `windows_resolution` setting), and the
    /// size the running processes have, the setting's when the first of
    /// them started.
    pub desktop: crate::config::DesktopSize,
    own_size: version::OwnSize,
    /// The system locale (the `windows_locale` setting), and the locale
    /// the running processes see, the setting's when the first of them
    /// started (nls.rs).
    pub locale: nls::Win32Locale,
    /// The shims every program gets as it starts (the `windows_shims`
    /// setting).
    pub shims: shims::Shims,
    /// When window timers come (the `window_timers` setting), for the
    /// programs that run too: a state doesn't hold it, and one that is
    /// loaded goes on with the machine's (`has_fast_window_timers`).
    pub window_timers: crate::config::WindowTimers,
    /// Where Arial, Times New Roman and Courier New are drawn from (the
    /// `windows_fonts` setting, which `Outlines::set` takes), and the font
    /// files read for it.
    pub outlines: gdi32::outlines::Outlines,
    /// How the Indeo 3 codec dithers to 8 bits (the `windows_indeo3_dither`
    /// setting).
    pub indeo3_dither: crate::config::Indeo3Dither,
    pub(crate) os_locale: nls::Win32Locale,
    /// The desktop's size as ChangeDisplaySettings set it, and the
    /// process that set it: None while its size and depth are its own
    /// (screen.rs). The depth it set is `desktop_depth`.
    desktop_size: Option<(u32, u32, u32)>,
    /// The built-in DLLs the system directory shows as files
    /// (dll_files.rs), as last shown.
    dll_files: Option<dll_files::Shown>,
    /// The log's trace of the calls of the built-in functions (the
    /// `windows_call_log` setting), which outlives the programs.
    pub(crate) trace: trace::Trace,
    /// The 3D trace (`--trace-3d`), which outlives the programs too.
    trace3d: Option<Box<trace3d::Trace3d>>,
    /// The program that starts at `START`: the one DOS loaded, or a
    /// RunOnce command's (`boot`).
    pending: Option<boot::Program>,
    /// The work of the session's boot (boot.rs).
    boot: boot::Boot,
    /// The processes, the one DOS started first. They run in that DOS
    /// process, which waits for the last of them to end.
    pub(crate) processes: Vec<Process>,
    /// The process whose thread runs, or whose idle loop.
    pub(crate) running: usize,
    /// The host asked to stop this waiting child at the next idle trap.
    /// Running a thread again cancels the request.
    stop_child: Option<u32>,
    /// Where the processes' pages come from.
    pool: Option<memory::Pool>,
    /// Whether a page went out to the page file (`memory::page_out`)
    /// since the processor's TLB was last flushed: whoever has the
    /// processor flushes it before the program runs on.
    pub(crate) tlb_stale: bool,
    /// What the page file did since the emulator started, for the
    /// debugger's status.
    pub(crate) paging: memory::PagingCounts,
    /// The older images of built-in DLLs the state that was loaded had,
    /// which a process started since gets too. A load works them out again
    /// (`stub_tables::mend`).
    pub(crate) older_images: Vec<stub_tables::SharedImage>,
    /// The kernel objects, which the processes' handles are of.
    pub(crate) objects: object::Objects,
    /// The DOS process the programs run in, and the stack its DOS stub
    /// had, where real-mode handlers of hardware interrupts run.
    pub(crate) psp: u16,
    pub(crate) rm_stack: (u16, u16),
    /// The A20 gate and CR4 before the first program started.
    a20: bool,
    cr4: u32,
    /// The protected-mode CR4 saved across real-mode calls (`enter_real` / `enter_user`).
    pm_cr4: crate::savestate::Since<{ system::PM_CR4_SAVED }, u32>,
    /// The real-mode code the system called for the program and waits
    /// for, the innermost last (realmode.rs).
    real_mode: Vec<realmode::Frame>,
    /// The exit code of the program DOS started, which DOS gets when the
    /// last program ends.
    exit_code: u32,
    /// Why this session's programs ended.
    last_words: LastWords,
    /// When the running thread's turn started, by the clock's
    /// microseconds.
    pub slice_start: u64,
    /// The threads that a thread of a higher priority took the processor
    /// from (`thread::preempt`), the last one taken from last: each by its
    /// id, and how much of its turn it had used, in microseconds. When the
    /// running thread stops or its turn ends, the last of them that can
    /// run goes on with the rest of its turn.
    preempted: Vec<(u32, u64)>,
    /// When the first timed wait of a thread ends, by the clock's
    /// microseconds (`thread::schedule_waits`), so that a Sleep ends on
    /// time rather than at the next interrupt. Worked out again after a
    /// load.
    pub(crate) wait_due: Option<u64>,
    /// When the running thread's turn ends, by the clock's microseconds
    /// (`thread::turn_due`), so that another thread that is ready takes
    /// over then rather than at the BIOS's next interrupt. Worked out
    /// again after a load.
    pub(crate) turn_due: Option<u64>,
    /// What programs wrote to DR0 to DR3 with a MOV, which Windows 98
    /// keeps beside the threads' debug registers (`seh::pass_over`). A
    /// state doesn't keep them: they are 0 after a load.
    pub(crate) written_dr: [u32; 4],
    /// The emulated time and the instructions each thread has had, by its
    /// id (0 for the idle loop), and where the running one's share began
    /// (`thread::charge`). Not kept in a save state.
    pub(crate) times: thread::Times,
    /// Where the system's time was taken from the machine's clock
    /// (`kernel32::time::now`). Worked out again after a load.
    pub(crate) system_clock: Option<kernel32::time::Anchor>,
    /// How many times programs have called functions of the system's
    /// modules, built-in or missing (`service`), to tell whether a thread
    /// called anything between two polls.
    pub calls: u64,
    /// How many process and thread ids have been given out.
    ids: u32,
    /// The id of the process DOS started, whose exit code DOS gets.
    pub(crate) root: u32,
    /// The registry, which ADVAPI32's functions work on.
    pub(crate) registry: registry::Registry,

    /// The file mappings' memory, by the index their objects keep.
    sections: Vec<Option<mapping::Section>>,
    /// Whether a mapping may have lost its last view since the mappings
    /// were last swept (`kernel32::sweep_mappings`): a view was unmapped
    /// or a process ended. An object that went says so in `objects`.
    pub(crate) mappings_due: bool,
    /// Counts of the work on each call's path, for the debugger. Not kept
    /// in a save state, and kept when a program ends or a state loads
    /// (`reset`), so that they count from the emulator's start.
    pub call_counts: CallCounts,
    /// The place in the running process's `stub_pages` of the page that
    /// the last call came from, where `in_stub_page` looks first: calls
    /// come from the same DLL's stubs many times in a row.
    last_stub_page: std::cell::Cell<usize>,

    /// The current directories SetCurrentDirectoryA was given with long
    /// names, as (the directory in short names, as DOS has it; as given),
    /// of the program whose directories DOS has (directories.rs).
    long_dirs: Vec<(String, String)>,
    /// The console's input and output modes (SetConsoleMode), or None
    /// for those it starts with.
    console_mode: Option<(u32, u32)>,

    /// USER's and GDI's state: windows, messages, and what GDI draws
    /// with. They are the system's, shared by the processes.
    pub(crate) user: user32::State,
    gdi: gdi32::State,
    /// The Win16 tasks' state (src/win16), whose process is one of
    /// `processes`.
    pub win16: crate::win16::State,
    /// The serial ports Win32 programs have open (kernel32/comm.rs).
    pub comm: Vec<kernel32::comm::Port>,
    /// The WaitCommEvents under way on them.
    pub(crate) comm_waits:
        crate::savestate::Since<{ IO_WAITS_SAVED }, Vec<kernel32::comm::EventWait>>,

    /// COM's and the DirectX and multimedia DLLs' state, the system's,
    /// and how many GUIDs CoCreateGuid made.
    ole: ole32::State,
    ddraw: ddraw::State,
    d3d8: d3d8::State,
    dsound: dsound::State,
    dinput: dinput::State,
    winmm: winmm::State,
    glide: glide::State,
    /// OpenGL's contexts and pixel formats (opengl32/).
    opengl32: opengl32::State,
    guids: u32,
    /// DirectMusic's objects (dmusic/).
    dmusic: dmusic::State,
    /// DirectShow's objects (dshow/).
    dshow: dshow::State,
    /// The common controls' state, the system's.
    comctl32: comctl32::State,
    /// The common dialogs' state.
    comdlg32: comdlg32::State,
    /// SHELL32's: its shell links.
    shell: shell32::State,
    /// DPLAYX's DirectPlay objects.
    dplay: dplayx::State,
    /// DDEML's instances, string and data handles and conversations.
    dde: user32::ddeml::State,
    /// The global atom table (GlobalAddAtomA).
    atoms: kernel32::atom::Table,
    /// WNASPI32's CD-ROM drive.
    wnaspi32: wnaspi32::State,
    /// OLEAUT32's type libraries and error objects.
    oleaut32: oleaut32::State,
    /// MSACM32's streams.
    msacm32: msacm32::State,
    /// DPNET's DirectPlay 8 objects.
    dpnet: dpnet::State,
    /// The DOS program a Windows program started (dosvm.rs).
    pub(crate) dosvm: crate::savestate::Since<{ dosvm::DOSVM_SAVED }, dosvm::State>,
    /// Whose current directories DOS has, and DOS's own while a
    /// program's are there (directories.rs).
    directories:
        crate::savestate::Since<{ directories::DIRECTORIES_SAVED }, directories::State>,
    /// The emulated microseconds at which `thread::charge` last charged
    /// the running thread's run time (`Thread::run_micros`), None while
    /// no Win32 program runs. Saved, so a load goes on counting from it.
    pub(crate) run_mark: crate::savestate::Since<{ vxdldr::VXD_SAVED }, Option<u64>>,
    pub(crate) winsock_next: crate::savestate::Since<{ wsock32::STARTUP_SAVED }, u32>,
    /// The processes' Winsock datagram sockets (wsock32/udp.rs).
    pub(crate) winsock_sockets:
        crate::savestate::Since<{ wsock32::SOCKETS_SAVED }, wsock32::udp::Sockets>,
    /// WININET's sessions (wininet.rs).
    pub(crate) wininet: crate::savestate::Since<{ wininet::HANDLES_SAVED }, wininet::State>,
    /// How long Windows had run when the machine's clock started, which
    /// its clocks add (`idle::Uptime`).
    pub(crate) uptime: crate::idle::Uptime,
}

impl Win32 {
    /// No process: as after a program ends. The settings stay,
    /// `builtin_windows`'s `on_demand` among them: the shell's reload after
    /// each program and a state's load come through here.
    pub fn reset(&mut self) {
        *self = Win32 {
            enabled: self.enabled,
            on_demand: self.on_demand,
            guest_dlls: self.guest_dlls.take(),
            guest_replace: std::mem::take(&mut self.guest_replace),
            version: self.version,
            depth: self.depth,
            depth_picked: self.depth_picked,
            page_file_bytes: self.page_file_bytes,
            paging_hint: self.paging_hint.over_reset(),
            desktop: self.desktop,
            locale: self.locale,
            shims: self.shims,
            window_timers: self.window_timers,
            outlines: self.outlines.for_next_program(),
            indeo3_dither: self.indeo3_dither,
            dll_files: self.dll_files.take(),
            trace: trace::Trace::new(self.trace.level()),
            trace3d: self.trace3d.take(),
            call_counts: self.call_counts,
            // The machine's clocks go on after a program ends.
            uptime: self.uptime,
            ..Win32::default()
        };
    }

    /// The disc in CD-ROM drive `drive` changed (`has_disc`: one went
    /// in), at `now` (PIT ticks): WNASPI32's drive reports it.
    pub fn cd_changed(&mut self, drive: u8, has_disc: bool, now: u64) {
        wnaspi32::media_changed(&mut self.wnaspi32, drive, has_disc, now);
    }

    /// Make again what a state doesn't keep and the section's code
    /// needs: the programs of Direct3D's vertex shaders. THHOOK's table
    /// is looked up again when it is next needed. In an older state, the
    /// WebBrowser controls' frames get the keys they have now, and the
    /// windows the paint flags.
    pub fn after_load(&mut self) {
        self.last_words = LastWords::default();
        self.d3d8.after_load();
        user32::paint::after_load(&mut self.user);
        self.win16.thhook_table = 0;
        user32::input::fronts_after_load(&mut self.user);
        for process in &mut self.processes {
            shdocvw::after_load(&mut process.shdocvw.0);
        }
    }

    /// Whether a Windows program is running, or a DOS program one
    /// started, which may outlive them all (dosvm.rs).
    pub fn active(&self) -> bool {
        !self.processes.is_empty() || dosvm::running(self)
    }

    /// Whether the machine has the built-in Windows' files: always while
    /// it is on, and on demand only while a program of its starts or
    /// runs.
    pub fn shown(&self) -> bool {
        self.enabled && (!self.on_demand || self.active() || self.pending())
    }

    /// Whether a program has the 3dfx card open through Glide
    /// (grSstWinOpen), whose picture the card then shows.
    pub fn glide_open(&self) -> bool {
        self.glide.owner != 0
    }

    /// Whether Windows' display driver is displaced by raw VGA access.
    pub fn raw_vga_shown(&self) -> bool {
        ddraw::display::raw_vga_has_display(self.ddraw.display.mode_owner)
    }

    /// Whether DOS loaded a Win32 program that hasn't started yet.
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    /// The extended memory the processes hold, as (address, bytes): for
    /// the XMS pool after a state is loaded.
    pub fn reservations(&self) -> Vec<(u32, u32)> {
        self.pool.iter().map(|p| (p.base, p.len)).collect()
    }

    /// The physical pages the processes take theirs from, and the page
    /// file, once the built-in Windows has its memory.
    pub(crate) fn pool(&self) -> Option<&memory::Pool> {
        self.pool.as_ref()
    }

    /// The running program's modules (name, base, size), for debuggers.
    pub fn modules(&self) -> Vec<(String, u32, u32)> {
        self.processes
            .get(self.running)
            .iter()
            .flat_map(|p| p.modules.iter().map(|m| (m.name.clone(), m.base, m.size)))
            .collect()
    }

    /// When WinMM next has work to do (its timers, MIDI streams and MCI
    /// devices), a thread's wait times out, the running thread's turn ends
    /// or a serial port is looked at for an overlapped WaitCommEvent, in
    /// PIT ticks, for the bus's timer events.
    pub fn next_event(&self) -> Option<u64> {
        let saver = Some(self.user.input.saver_due).filter(|&due| due != 0);
        let dos = dosvm::start_time(self);
        let turns = dosvm::turn_time(self);
        let desktop = self.desktop_waits();
        let port = kernel32::comm::due(self);
        let micros = [
            self.winmm.due,
            self.wait_due,
            self.turn_due,
            saver,
            dos,
            turns,
            desktop,
            port,
        ]
        .into_iter()
        .flatten()
        .min()?;
        Some(crate::timer::mul_div_ceil(micros, crate::timer::PIT_HZ, 1_000_000))
    }

    /// When the desktop comes on the screen for a GUI program that has
    /// shown no window (`show_desktop_for`), in emulated microseconds.
    /// None while it is there, while DirectDraw, Glide or a DOS program
    /// has the screen, and while the program, or one started after it,
    /// shows a console (`shows_console`), which is the DOS screen.
    fn desktop_waits(&self) -> Option<u64> {
        let dos = dosvm::children::has_screen(self);
        if self.user.desktop || self.ddraw.display.mode.0 != 0 || dos {
            return None;
        }
        self.without_console()
            .filter(|p| self.keeps_desktop(p))
            .filter_map(|p| Some(*p.desktop_at).filter(|&at| at != 0))
            .min()
    }

    /// The programs started after the last one that shows a console
    /// (`shows_console`): those that can have the desktop, while the
    /// console, the DOS screen, isn't in use by a program that they wait
    /// for.
    fn without_console(&self) -> impl Iterator<Item = &Process> {
        (self.processes.iter().rev()).take_while(|p| !shows_console(self, p))
    }

    /// Whether the program `p` is one for the GUI subsystem that has the
    /// desktop (`show_desktop_for`). The Win16 process isn't while it only
    /// makes Win32 programs' 16-bit calls, which are there themselves.
    fn keeps_desktop(&self, p: &Process) -> bool {
        p.idle_event.is_some()
            && !(p.id == self.win16.pid && crate::win16::flat::only_clients(self))
    }

    /// The scale of what the MIDI synthesizer plays (left, right): the
    /// MIDI device's volume and the mixer's, and DirectMusic's master
    /// volume.
    pub fn midi_gain(&self) -> (f32, f32) {
        let (l, r) = winmm::midi::gain(&self.winmm);
        let master = dmusic::gain(&self.dmusic);
        (l * master, r * master)
    }

    /// The scale of what the CD drive plays: the mixer's CD line.
    pub fn cd_gain(&self) -> (f32, f32) {
        self.winmm.mixer.cd_gain()
    }

    /// Whether that time, or the time the sound device next needs its
    /// tick (`audio_next_event`), has come at PIT tick `now` (`timer`).
    #[inline]
    pub fn due(&self, now: u64) -> bool {
        [self.next_event(), self.dsound.due, self.winmm.wave.due]
            .into_iter()
            .flatten()
            .any(|t| t <= now)
    }

    /// A new process or thread id: as on Windows 95, a large number,
    /// which programs only compare.
    pub(crate) fn new_id(&mut self) -> u32 {
        self.ids += 1;
        0xFFF0_0000 + self.ids * 0x24
    }
}

/// WinMM's or the sound device's time for work came, a thread's wait
/// timed out or the running thread's turn ended (`Win32::due`), between
/// two instructions: the work is done, and if the program's code was
/// running, a thread of a higher priority that it readied (the
/// multimedia thread, whose callbacks ran at interrupt time on Windows
/// 95) or one whose wait timed out runs at once (`thread::preempt`), and
/// at the end of a turn the next thread in turn does
/// (`thread::turn_over`).
pub fn timer(cpu: &mut Cpu) {
    let now = cpu.bus.clock.now_micros();
    // A DOS program that waited long enough starts, and the rest of what
    // is due is done at the next event.
    if dosvm::start_time(&cpu.bus.win32).is_some_and(|due| due <= now) {
        let in_program = in_program(cpu);
        if dosvm::start_due(cpu, in_program) {
            return;
        }
    }
    // The DOS program's or the Windows threads' turn ended, and the rest
    // of what is due is done at the next event, by the side that has the
    // processor then.
    if dosvm::turn_time(&cpu.bus.win32).is_some_and(|due| due <= now) {
        let in_program = in_program(cpu);
        if dosvm::turn_over(cpu, in_program) {
            return;
        }
    }
    if cpu.bus.win32.turn_due.is_some_and(|due| due <= now) {
        let in_program = in_program(cpu);
        thread::turn_over(cpu, in_program);
    }
    // A wait that ended before its time out (its object was signaled)
    // leaves its event behind: with nothing else due it does nothing, as
    // in a machine loaded from a state, which has no such event.
    let ticks = cpu.bus.clock.now_ticks();
    let w = &cpu.bus.win32;
    let others = w.winmm.due.is_some_and(|d| d <= now)
        || user32::saver::due(w, now)
        || desktop_due(w, now)
        || kernel32::comm::due(w).is_some_and(|d| d <= now)
        || [w.dsound.due, w.winmm.wave.due]
            .into_iter()
            .flatten()
            .any(|t| t <= ticks);
    // A timed wait that ended in a DOS program's turn ends that turn soon.
    if thread::wait_due(w, 0).is_some_and(|d| d <= now) {
        dosvm::wait_ended(cpu, now);
    }
    let w = &cpu.bus.win32;
    if !others && thread::wait_due(w, 0).is_none_or(|d| d > now) {
        cpu.bus.win32.wait_due = thread::wait_due(&cpu.bus.win32, now);
        cpu.bus.reschedule_timers();
        return;
    }
    cpu.bus.win32.winmm.due = None;
    cpu.bus.win32.wait_due = None;
    if cpu.bus.win32.processes.is_empty() {
        cpu.bus.win32.dsound.due = None;
        cpu.bus.win32.winmm.wave.due = None;
        cpu.bus.win32.user.input.saver_due = 0;
        cpu.bus.win32.comm_waits.clear();
        cpu.bus.reschedule_timers();
        return;
    }
    desktop_tick(cpu);
    user32::saver::tick(cpu);
    if in_program(cpu) {
        thread::preempt(cpu);
        // A Win16 task's callback that the work queued, such as a wave
        // block's MM_WOM_DONE, is made now, between the task's
        // instructions, as Windows 3.1 makes it at interrupt time: its
        // next instruction may read the block's WHDR_DONE (#3745).
        crate::win16::interrupt_calls16(cpu);
    } else {
        winmm::tick(cpu);
        dsound::tick(cpu);
        // A DOS program's turn ends soon for a thread whose serial port's
        // event came, as for one whose timed wait ended.
        if kernel32::comm::tick(cpu) {
            dosvm::wait_ended(cpu, now);
        }
    }
    // The first timed wait's end; winmm::schedule reschedules the bus's
    // timer events for it and WinMM's own.
    let now = cpu.bus.clock.now_micros();
    cpu.bus.win32.wait_due = thread::wait_due(&cpu.bus.win32, now);
    winmm::schedule(cpu);
}

/// Whether a thread of a program runs its code at level 3, where the
/// system may switch threads.
fn in_program(cpu: &Cpu) -> bool {
    cpu.pe()
        && !cpu.v86()
        && cpu.cpl == 3
        && !realmode::waiting(cpu)
        && running(cpu).is_some_and(|p| p.current.is_some())
}

/// The running process.
pub(crate) fn process(cpu: &mut Cpu) -> &mut Process {
    let win32 = &mut cpu.bus.win32;
    win32
        .processes
        .get_mut(win32.running)
        .expect("a Win32 process")
}

/// The base of the module `name` names in the running process, by its
/// path or its file name (`Process::module_named`).
fn running_module_named(cpu: &Cpu, name: &str) -> Option<u32> {
    let win32 = &cpu.bus.win32;
    win32
        .processes
        .get(win32.running)?
        .module_named(&cpu.bus.disk, name)
}

/// The running thread's last error (GetLastError), which its TIB holds
/// where Windows 98 has it, so that a program reading `fs:[60h]` and
/// KERNEL32's code read the same; 0 while no thread has a TIB.
pub(crate) fn last_error(cpu: &mut Cpu) -> u32 {
    match process(cpu).tib {
        0 => 0,
        tib => cpu.bus.guest_read_32(tib + loader::TIB_LAST_ERROR),
    }
}

/// Set the running thread's last error (SetLastError) to `code`.
pub(crate) fn set_last_error(cpu: &mut Cpu, code: u32) {
    let tib = process(cpu).tib;
    if tib != 0 {
        cpu.bus.guest_write_32(tib + loader::TIB_LAST_ERROR, code);
    }
}

/// The functions of the built-in DLL `name` in its table's order, which
/// the places of their stubs follow; None for a DLL that isn't built in.
/// The tests make images of older tables with it.
#[doc(hidden)]
pub fn builtin_functions(name: &str) -> Option<Vec<&'static str>> {
    let dll = stubs::DLLS[stubs::find_dll(name)?];
    Some(dll.apis.iter().map(|a| a.name).collect())
}

/// `len` bytes of the running process's memory at `lin`, whether its
/// pages are in memory or in the page file; None where it has none. For
/// the tests, which change what an older build would have left there.
#[doc(hidden)]
pub fn process_bytes(cpu: &Cpu, lin: u32, len: usize) -> Option<Vec<u8>> {
    loader::peek(&cpu.bus, &running(cpu)?.memory, lin, len)
}

/// Write `data` to the running process's memory at `lin`, as
/// `process_bytes` reads it.
#[doc(hidden)]
pub fn write_process_bytes(cpu: &mut Cpu, lin: u32, data: &[u8]) -> Option<()> {
    let memory = running(cpu)?.memory.clone();
    memory.write(&mut cpu.bus, lin, data)
}

/// A vertex shader's function and the vertices to run it on, made
/// ready as a draw finds them: for the instruction-count benchmark of
/// software vertex processing (`benches/icount.rs`).
#[doc(hidden)]
pub struct VertexShaderBench {
    program: d3d8::program::Program,
    regs: Vec<[[f32; 4]; d3d8::shader::REGISTERS]>,
}

/// Make the function `tokens` (from its version token to its end) ready
/// to run on the vertices `inputs`, each with its registers v0 to v15:
/// what CreateVertexShader and a draw's fetch of the vertices do.
#[doc(hidden)]
pub fn vertex_shader_bench(tokens: &[u32], inputs: &[[[f32; 4]; 16]]) -> VertexShaderBench {
    let regs = inputs
        .iter()
        .map(|v| {
            let mut r = [[0.0, 0.0, 0.0, 1.0]; d3d8::shader::REGISTERS];
            r[..16].copy_from_slice(v);
            r
        })
        .collect();
    VertexShaderBench {
        program: d3d8::program::Program::compile(tokens).expect("a function it runs"),
        regs,
    }
}

/// Run the function on each vertex with the float constants
/// `constants` (as their bits, as a device keeps them), as a draw does:
/// each vertex's clip position.
#[doc(hidden)]
pub fn vertex_shader_bench_run(b: &VertexShaderBench, constants: &[[u32; 4]]) -> Vec<[f32; 4]> {
    let bindings = b.program.bindings(constants, &[], &[]);
    b.program
        .run(&bindings, &b.regs)
        .iter()
        .map(|o| o.position)
        .collect()
}

/// A draw for Direct3D's pipeline as OPENGL32 makes it on a card with
/// two texture units: vertices with a position, a color and two sets of
/// texture coordinates, a perspective projection, and the triangles of
/// a grid. For the instruction-count benchmark of the pipeline
/// (`benches/icount.rs`).
#[doc(hidden)]
pub struct PipelineBench {
    setup: ddraw::d3d::pipeline::Setup,
    layout: ddraw::d3d::pipeline::Layout,
    vertices: Vec<ddraw::d3d::pipeline::Vertex>,
    prims: Vec<ddraw::d3d::pipeline::Prim>,
}

/// A `PipelineBench` of a grid of `side` by `side` vertices in front of
/// the eye, all of it on the screen. A side is 2 at least.
#[doc(hidden)]
pub fn pipeline_bench(side: usize) -> PipelineBench {
    use ddraw::d3d::pipeline::{self, Layout, Setup, Vertex, ViewMap};
    assert!(side >= 2, "a grid of one square at least");
    let (near, far) = (1.0f32, 100.0f32);
    let q = far / (far - near);
    // A perspective projection with a field of view of 90 degrees and
    // a 4:3 aspect, as D3DX makes it.
    #[rustfmt::skip]
    let projection = [
        0.75, 0.0, 0.0, 0.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, q, 1.0,
        0.0, 0.0, -q * near, 0.0,
    ];
    let setup = Setup {
        projection,
        view_map: ViewMap::dx7(0, 0, 640, 480, 0.0, 1.0),
        screen_stages: 2,
        ..Setup::default()
    };
    let layout =
        Layout::of(pipeline::FVF_XYZ | pipeline::FVF_DIFFUSE | 2 << 8).expect("a valid FVF");
    let at = |i: usize| i as f32 / (side - 1) as f32;
    let vertices = (0..side * side)
        .map(|k| {
            let (u, v) = (at(k % side), at(k / side));
            let mut vertex = Vertex {
                position: [u * 4.0 - 2.0, v * 3.0 - 1.5, 3.0 + u, 1.0],
                diffuse: Some(0xFF80_4000 | (k as u32 & 0xFF)),
                ..Vertex::default()
            };
            vertex.tex[0] = [u, v, 0.0, 1.0];
            vertex.tex[1] = [u * 0.5, v * 0.5, 0.0, 1.0];
            vertex
        })
        .collect();
    let s = side as u32;
    let mut order = Vec::new();
    // Each square's two triangles clockwise on the screen, where the
    // next row is higher up, so that the default culling of
    // counterclockwise ones keeps them all.
    for k in (0..s * (s - 1)).filter(|k| k % s != s - 1) {
        order.extend([k, k + s, k + 1, k + 1, k + s, k + s + 1]);
    }
    let prims = pipeline::assemble(pipeline::TRIANGLELIST, &order).expect("triangles");
    PipelineBench {
        setup,
        layout,
        vertices,
        prims,
    }
}

/// Run the draw through the pipeline as `d3d::draw` does: its vertices
/// transformed, then its triangles clipped and made screen vertices for
/// a rasterizer that counts them. Gives the count of triangles drawn.
#[doc(hidden)]
pub fn pipeline_bench_run(b: &PipelineBench) -> u32 {
    use ddraw::d3d::pipeline;
    let processed = pipeline::process(&b.setup, &b.vertices, &b.layout);
    let mut counter = pipeline::Counter::default();
    pipeline::draw(&b.setup, &processed, &b.prims, &mut counter);
    counter.triangles
}

/// Draws as a Direct3D 1 execute buffer makes them, as G-Police's do:
/// one array of transformed vertices (`D3DTLVERTEX`), then many
/// TRIANGLE instructions of two triangles each, one for each texture,
/// with flat and Gouraud shading in turn. Each instruction is a draw of
/// its own over the whole array, as `execute` sends it. For the
/// instruction-count benchmark of the pipeline (`benches/icount.rs`).
#[doc(hidden)]
pub struct ExecuteBench {
    setups: [ddraw::d3d::pipeline::Setup; 2],
    vertices: Vec<ddraw::d3d::pipeline::Processed>,
    draws: Vec<Vec<ddraw::d3d::pipeline::Prim>>,
}

/// An `ExecuteBench` of `quads` squares on the screen, four vertices
/// each, every square a draw of two triangles, clockwise so that the
/// default culling keeps them.
#[doc(hidden)]
pub fn execute_bench(quads: usize) -> ExecuteBench {
    use ddraw::d3d::pipeline::{self, Layout, Prim, Setup, Vertex, ViewMap};
    let setup = Setup {
        view_map: ViewMap::dx7(0, 0, 640, 480, 0.0, 1.0),
        ..Setup::default()
    };
    let flat = Setup {
        shade: pipeline::SHADE_FLAT,
        ..setup.clone()
    };
    let layout = Layout::of(pipeline::FVF_TLVERTEX).expect("a valid FVF");
    let input: Vec<Vertex> = (0..quads * 4)
        .map(|k| {
            let q = k / 4;
            let (x, y) = ((q % 30) as f32 * 20.0, (q / 30 % 22) as f32 * 20.0);
            let (dx, dy) = ((k & 1) as f32 * 16.0, (k >> 1 & 1) as f32 * 16.0);
            let mut vertex = Vertex {
                position: [x + dx, y + dy, 0.5, 0.5],
                diffuse: Some(0xFF80_4000 | (k as u32 & 0xFF)),
                specular: Some(0x0010_2030),
                ..Vertex::default()
            };
            vertex.tex[0] = [dx / 16.0, dy / 16.0, 0.0, 1.0];
            vertex
        })
        .collect();
    let vertices = pipeline::process(&setup, &input, &layout);
    let draws = (0..quads as u32)
        .map(|q| {
            let k = q * 4;
            vec![
                Prim::Triangle([k, k + 1, k + 2], k, 0),
                Prim::Triangle([k + 2, k + 1, k + 3], k + 2, 0),
            ]
        })
        .collect();
    ExecuteBench {
        setups: [setup, flat],
        vertices,
        draws,
    }
}

/// Run each draw of `b` through the pipeline as an execute buffer's
/// TRIANGLE instruction does, for a rasterizer that counts them. Gives
/// the count of triangles drawn.
#[doc(hidden)]
pub fn execute_bench_run(b: &ExecuteBench) -> u32 {
    use ddraw::d3d::pipeline;
    let mut counter = pipeline::Counter::default();
    for (k, prims) in b.draws.iter().enumerate() {
        pipeline::draw(&b.setups[k % 2], &b.vertices, prims, &mut counter);
    }
    counter.triangles
}

/// A draw that uses few of a long range of transformed vertices, all of
/// which count in the clip status's extents, as Project IGI makes
/// thousands of a second. For the instruction-count benchmark of that
/// count (`ddraw::d3d::draw::count_in_place`, `benches/icount.rs`).
#[doc(hidden)]
pub struct ClipStatusBench {
    setup: ddraw::d3d::pipeline::Setup,
    layout: ddraw::d3d::pipeline::Layout,
    /// The vertices, in the RAM that `pages` are of.
    ram: Vec<u8>,
    pages: crate::bus::guest::GuestPages,
    count: usize,
}

/// A `ClipStatusBench` of `count` vertices.
#[doc(hidden)]
pub fn clip_status_bench(count: usize) -> ClipStatusBench {
    use ddraw::d3d::pipeline::{self, Layout, Setup};
    let setup = Setup::default();
    let layout = Layout::of(pipeline::FVF_TLVERTEX).expect("a valid FVF");
    let ram: Vec<u8> = (0..count)
        .flat_map(|k| {
            let (x, y) = ((k * 37 % 640) as f32, (k * 53 % 480) as f32);
            [x, y, 0.5, 1.0, 0.0, 0.0, 0.0, 0.0].map(f32::to_le_bytes)
        })
        .flatten()
        .collect();
    let pages = crate::bus::guest::GuestPages {
        first: 0,
        len: ram.len(),
        pages: (0..ram.len()).step_by(0x1000).collect(),
    };
    ClipStatusBench {
        setup,
        layout,
        ram,
        pages,
        count,
    }
}

/// Take the vertices of `b` in once. Gives their extents.
#[doc(hidden)]
pub fn clip_status_bench_run(b: &ClipStatusBench) -> Option<[f32; 4]> {
    ddraw::d3d::draw::count_in_place(&b.setup, &b.pages, &b.ram, &b.layout, b.count)
}

/// The vtables of the built-in DLL with the most of them, by address,
/// for the instruction-count benchmark of the lookup each COM call
/// makes (`com::interface_of`, `benches/icount.rs`).
#[doc(hidden)]
pub struct ComLookupBench {
    dll: usize,
    addresses: Vec<u32>,
}

/// A `ComLookupBench` of every vtable of the DLL with the most.
#[doc(hidden)]
pub fn com_lookup_bench() -> ComLookupBench {
    let dll = (0..stubs::DLLS.len())
        .max_by_key(|&d| stubs::DLLS[d].vtables.len())
        .expect("built-in DLLs");
    let addresses = (0..stubs::DLLS[dll].vtables.len())
        .map(|v| stubs::vtable_address(dll, v))
        .collect();
    ComLookupBench { dll, addresses }
}

/// Look each of `b`'s vtables up by its address, as a COM call does.
/// Gives the sum of their places in the DLL's list.
#[doc(hidden)]
pub fn com_lookup_bench_run(b: &ComLookupBench) -> usize {
    let found = b.addresses.iter().map(|&a| com::vtable_index(b.dll, a));
    found.map(|i| i.expect("a vtable")).sum()
}

/// A 256x256 texture with its eight mipmap levels, linked as
/// CreateSurface links them, for the instruction-count benchmark of
/// the walk through a texture's levels that the HALs make for each draw
/// (`ddraw::d3d::texture::next_level`, `benches/icount.rs`).
#[doc(hidden)]
pub struct TextureLevelsBench {
    cpu: Box<Cpu>,
    top: u32,
}

/// A `TextureLevelsBench` on a machine with `root` as its C:.
#[doc(hidden)]
pub fn texture_levels_bench(root: std::path::PathBuf) -> TextureLevelsBench {
    use ddraw::surface::{DDSCAPS_COMPLEX, DDSCAPS_MIPMAP, DDSCAPS_TEXTURE, MEM_VIDEO, Surface};
    let mut cpu = Cpu::new(root);
    let caps = DDSCAPS_TEXTURE | DDSCAPS_MIPMAP | DDSCAPS_COMPLEX;
    let ids: Vec<u32> = (0..9)
        .map(|level| {
            let side = 256 >> level;
            let surface = Surface {
                caps: [caps, 0, 0, 0],
                width: side,
                height: side,
                pitch: side * 2,
                memory: MEM_VIDEO,
                ..Surface::default()
            };
            let object = ddraw::Object {
                surface: Some(surface),
                ..ddraw::Object::default()
            };
            ddraw::add_object(&mut cpu, object)
        })
        .collect();
    // CreateSurface's links: each level has the next attached, and the
    // top level has the others as its children.
    let pairs: Vec<(usize, usize)> = (1..ids.len()).map(|i| (i - 1, i)).collect();
    ddraw::links::make_complex(ddraw::state(&mut cpu), &ids, &pairs, false);
    for (i, &id) in ids.iter().enumerate() {
        let s = ddraw::state(&mut cpu).surface_mut(id).expect("a surface");
        s.root = if i == 0 { 0 } else { ids[0] };
        if i == 0 {
            s.children = ids[1..].to_vec();
        }
    }
    TextureLevelsBench { cpu, top: ids[0] }
}

/// Walk `b`'s texture from its top level to its last, 64 times, as 64
/// draws with it do. Gives the number of levels found.
#[doc(hidden)]
pub fn texture_levels_bench_run(b: &mut TextureLevelsBench) -> u32 {
    let mut found = 0;
    for _ in 0..64 {
        let mut at = b.top;
        while let Some(next) = ddraw::d3d::texture::next_level(&mut b.cpu, at) {
            found += 1;
            at = next;
        }
    }
    found
}

/// The running process, if there is one, for what only reads it.
pub(crate) fn running(cpu: &Cpu) -> Option<&Process> {
    cpu.bus.win32.processes.get(cpu.bus.win32.running)
}

/// Run `f` with the running process and the bus, for work on the
/// process's memory.
pub(crate) fn with_process<T>(
    cpu: &mut Cpu,
    f: impl FnOnce(&mut Process, &mut crate::bus::Bus) -> T,
) -> T {
    let index = cpu.bus.win32.running;
    let mut process = std::mem::take(&mut cpu.bus.win32.processes[index]);
    let result = f(&mut process, &mut cpu.bus);
    cpu.bus.win32.processes[index] = process;
    result
}

/// Write the ROM's part: the traps, and INT 21h for the end of a process.
pub fn install_rom(bus: &mut crate::bus::Bus) {
    let at = |offset: u16| ROM_BASE + offset as usize;
    bus.write_rom(at(START), &trap(ID_START));
    bus.write_rom(at(REAL_RETURN), &trap(ID_REAL_RETURN));
    let callbacks: Vec<u8> = (0..CALLBACK_SLOTS as u32)
        .flat_map(|slot| trap(ID_CALLBACK | slot))
        .collect();
    bus.write_rom(at(CALLBACKS), &callbacks);
    // INT 21h, then the return to the system.
    let mut exec = vec![0xCD, 0x21];
    exec.extend(trap(ID_REAL_RETURN));
    bus.write_rom(at(DOS_EXEC), &exec);
    let mut wait = trap(ID_DOS_WAIT).to_vec();
    wait.extend([0xEB, 0xF9]);
    bus.write_rom(at(DOS_WAIT), &wait);
    // INT 21h; and should DOS come back, again.
    bus.write_rom(at(EXIT), &[0xCD, 0x21, 0xEB, 0xFC]);
    let idt: Vec<u8> = (0..=255).flat_map(|v| trap(system::idt_id(v))).collect();
    bus.write_rom(at(IDT_TRAPS), &idt);
}

/// Whether `bytes` are a Windows 3.1 program the Win16 layer runs (an NE
/// file not marked for OS/2).
pub fn is_win16(bytes: &[u8]) -> bool {
    launcher::is_win16(bytes)
}

/// DOS loaded the program `filename` (its file is `bytes`) as an EXE: if
/// the built-in Windows is on, or on demand (`builtin_windows=auto`), make
/// a PE file start as a Win32 program, InstallShield's setup launcher as
/// the engine it unpacks (`launcher`), and any other Windows 3.1 program as
/// a Win16 task. Returns whether it does. Off, a notice says how to turn it
/// on.
pub fn prepare(cpu: &mut Cpu, filename: &str, bytes: &[u8]) -> bool {
    // OS/2 programs, Borland's DPMI16 (RTM) ones among them, and files
    // that don't parse run their DOS stub.
    // As does a file for another processor, on Windows 98 SE too (cases x18
    // to x20 of fixtures/probe-dos-starts-windows). A Windows 3.1 program of
    // which a part is missing fails there without its stub (case x26),
    // which a DOS program that a Windows program started finds here.
    let pe = rust_dos_pe::is_pe(bytes);
    let cut = dosvm::dos_turn(&cpu.bus.win32) && launcher::is_cut_win16(bytes);
    if pe && !launcher::is_for_386(bytes) || !pe && !cut && !launcher::is_win16(bytes) {
        return false;
    }
    let name = dos_file_name(filename);
    if !cpu.bus.win32.enabled {
        // A stub that is a program of its own runs as on plain DOS, with
        // no notice.
        if !stub_is_own_program(bytes) {
            cpu.bus.log_string(&format!(
                "[W32] {} is a Windows program, and the built-in Windows is off (builtin_windows=false \
                 in [emulator]): its DOS stub runs. builtin_windows=auto or true runs it",
                filename
            ));
            cpu.bus.notices.push((
                format!("{} is a Windows program", name),
                "The built-in Windows is off: set builtin_windows=auto".to_string(),
            ));
        }
        return false;
    }
    // On demand, a program whose DOS stub is a program of its own (a DOS
    // extender's loader, a DOS version of it) runs as on plain DOS.
    let starts = cpu.bus.win32.on_demand && !cpu.bus.win32.shown();
    if starts && stub_is_own_program(bytes) {
        cpu.bus.log_string(&format!(
            "[W32] {} is a Windows program with a DOS program of its own in front: on plain DOS \
             (builtin_windows=auto in [emulator]) that runs. builtin_windows=true runs the Windows program",
            filename
        ));
        return false;
    }
    // A DOS program the built-in Windows started starts a Windows program
    // beside those that run (dosvm/children.rs), but not from the handler
    // of a hardware interrupt.
    let in_box = dosvm::dos_turn(&cpu.bus.win32);
    if in_box && !dosvm::children::can_start(cpu) {
        cpu.bus.log_string(&format!(
            "[W32] {} is a Windows program, started by a DOS program inside a hardware \
             interrupt: its DOS stub runs",
            filename
        ));
        return false;
    }
    // Real-mode code that a Windows program called (with DPMI's INT 31h
    // AX=0300h, say) can't: `accepts` doesn't take `START` while a
    // Windows program runs.
    if !in_box && cpu.bus.win32.active() {
        cpu.bus.log_string(&format!(
            "[W32] {} is a Windows program, started by a Windows program's real-mode code: \
             its DOS stub runs",
            filename
        ));
        return false;
    }
    // Under a virtual-8086 monitor of the guest's (EMM386, Windows' 386
    // enhanced mode) the process can't take the processor (`accepts`):
    // the stub runs. The built-in monitor gives it up as for the DPMI
    // host.
    if !cpu.dos_mode() {
        cpu.bus.log_string(&format!(
            "[W32] {} is a Windows program, but DOS runs in virtual-8086 mode: its DOS stub runs",
            filename
        ));
        return false;
    }
    // InstallShield's setup launcher is replaced only now that a program
    // can start: `engine` unpacks files and logs that the engine runs.
    let path = cpu.program_path(filename);
    let engine = if pe {
        None
    } else {
        launcher::engine(cpu, &path, bytes, "")
    };
    // DOS writes the launcher's command tail to the PSP only once the
    // launcher has loaded, after this: the engine gets it before its own
    // arguments at START (`start_program`).
    let program = match engine {
        Some((engine, arguments)) => boot::Program {
            path: engine,
            engine_arguments: crate::savestate::Since(Some(arguments)),
            ..Default::default()
        },
        None => boot::Program {
            path,
            win16: !pe,
            ..Default::default()
        },
    };
    install_rom(&mut cpu.bus);
    // Keys typed before it started aren't its to read (`take_pressed`).
    cpu.bus.kbd.take_pressed();
    let kind = if program.win16 { "Windows 3.1" } else { "Win32" };
    cpu.bus.log_string(&format!("[W32] {} is a {} program", program.path, kind));
    if starts {
        cpu.bus.log_string(&format!(
            "[W32] The built-in Windows starts for {} (builtin_windows=auto in [emulator])",
            filename
        ));
        cpu.bus.notices.push((
            format!("The built-in Windows starts for {}", name),
            "On demand: builtin_windows=auto".to_string(),
        ));
    }
    cpu.bus.win32.pending = Some(program);
    cpu.set_cs(ROM_SEG);
    cpu.set_ip(START);
    true
}

/// A DOS program started a program with EXEC, by the name `name`, and its
/// PSP is ready. If it is the Win32 program just prepared, it gets its
/// command line and path here, as nothing else keeps that name.
pub fn started_by_exec(cpu: &mut Cpu, name: &str) {
    let path = match &cpu.bus.win32.pending {
        Some(p) if !p.win16 && p.line.is_none() && p.engine_arguments.is_none() => p.path.clone(),
        _ => return,
    };
    if path != cpu.program_path(name) {
        return;
    }
    let line = loader::dos_command_line(cpu, &path, Some(name));
    let was = cpu.bus.disk.set_long_name_call(true);
    let path = loader::dos_module_path(cpu, path);
    cpu.bus.disk.set_long_name_call(was);
    if let Some(program) = &mut cpu.bus.win32.pending {
        program.line = Some(line);
        program.path = path;
    }
}

/// The DOS path `path` with each name its 8.3 one.
pub(crate) fn short_path(cpu: &Cpu, path: &str) -> String {
    kernel32::path::short_path(cpu, path)
}

/// The DOS stub of a Windows program at least this long can be a program
/// of its own (`stub_is_own_program`). Of about 2,700 Windows 3.1 and
/// Win32 programs and DLLs from games and their setups, all but six have
/// a stub under 2 KB.
const OWN_STUB: usize = 2048;

/// Whether the DOS stub of the Windows program `bytes` is a program of
/// its own, such as the DOS installer in Lands of Lore 2's SETUP.EXE or a
/// DOS extender's loader: a stub of `OWN_STUB` bytes or more that never
/// names Windows. Stubs that only say the program needs Windows do,
/// whatever their size (Button Madness's is an 11 KB Borland C program).
/// The stub's code is the EXE's load image up to the new header: some
/// linkers' MZ headers give the whole file's size.
fn stub_is_own_program(bytes: &[u8]) -> bool {
    let word = |at: usize| {
        bytes.get(at..at + 2).map_or(0, |w| u16::from_le_bytes([w[0], w[1]]) as usize)
    };
    let (last, pages, header) = (word(2), word(4), word(8) * 16);
    let image = match last {
        0 => pages * 512,
        _ => pages.saturating_sub(1) * 512 + last,
    };
    let new_header = bytes
        .get(0x3C..0x40)
        .map_or(0, |d| u32::from_le_bytes([d[0], d[1], d[2], d[3]]) as usize);
    let end = image.min(new_header).min(bytes.len());
    let Some(stub) = bytes.get(header..end) else {
        return false;
    };
    stub.len() >= OWN_STUB && !stub.windows(7).any(|w| w.eq_ignore_ascii_case(b"windows"))
}

/// The file name at the end of the DOS path `path`.
fn dos_file_name(path: &str) -> &str {
    path.rsplit(['\\', '/', ':']).next().unwrap_or(path)
}

/// Whether the trap with id `id` at the physical address `phys_ip` is one
/// the built-in Windows runs, in the mode the processor is in; otherwise
/// it is an invalid opcode.
pub fn accepts(cpu: &Cpu, phys_ip: usize, id: u32) -> bool {
    let win32 = &cpu.bus.win32;
    match id_range(id) {
        IdRange::System if crate::bus::Bus::is_rom(phys_ip) => match id {
            ID_START => {
                let free = !win32.active() || dosvm::dos_turn(win32);
                cpu.dos_mode() && win32.pending.is_some() && free
            }
            ID_DOS_WAIT => cpu.dos_mode() && dosvm::children::at_wait(win32),
            ID_REAL_RETURN => cpu.dos_mode() && realmode::in_call(cpu),
            _ if id & SYSTEM_KIND == ID_CALLBACK => {
                cpu.dos_mode() && crate::win16::dpmi::has_callback(cpu, id as u8 as usize)
            }
            _ => id & SYSTEM_KIND == ID_IDT && cpu.pm() && cpu.cpl == 0 && win32.active(),
        },
        IdRange::System | IdRange::Unused => false,
        IdRange::Function | IdRange::Missing(_) => in_stub_page(cpu, phys_ip),
    }
}

/// Whether `phys_ip` is in one of the running process's pages of stubs,
/// where its program calls the built-in DLLs' functions, at privilege
/// level 3 in protected mode.
pub(crate) fn in_stub_page(cpu: &Cpu, phys_ip: usize) -> bool {
    let Some(process) = running(cpu) else {
        return false;
    };
    if !cpu.pm() || cpu.cpl != 3 {
        return false;
    }
    let page = (phys_ip >> 12) as u32;
    let last = &cpu.bus.win32.last_stub_page;
    if process.stub_pages.get(last.get()) == Some(&page) {
        return true;
    }
    let found = process.stub_pages.iter().position(|&p| p == page);
    last.set(found.unwrap_or(0));
    found.is_some()
}

/// Run the trap with id `id` (see `accepts`).
pub fn service(cpu: &mut Cpu, id: u32) {
    match id {
        ID_START if dosvm::dos_turn(&cpu.bus.win32) => dosvm::children::start(cpu),
        ID_START => start(cpu),
        ID_DOS_WAIT => dosvm::children::wait(cpu),
        ID_REAL_RETURN => realmode::returned(cpu),
        _ if id & SYSTEM_KIND == ID_CALLBACK => {
            crate::win16::dpmi::callback(cpu, id as u8 as usize)
        }
        _ if id & SYSTEM_KIND == ID_IDT => system::idt(cpu, id as u8),
        // The rest are calls: of built-in functions, or of functions the
        // built-in Windows doesn't have.
        _ => {
            cpu.bus.win32.calls = cpu.bus.win32.calls.wrapping_add(1);
            // OpenGL's draws that wait are drawn before a function
            // that may read what they draw or change what they name.
            if cpu.bus.win32.opengl32.waiting.is_some() {
                opengl32::flush_before(cpu, id);
            }
            if let IdRange::Missing(index) = id_range(id) {
                missing(cpu, index);
            } else if crate::win16::in_16bit_code(cpu) {
                // A system module's stub, called by 16-bit code.
                crate::win16::call(cpu, id);
            } else {
                stubs::call(cpu, id);
            }
        }
    }
}

/// The program DOS loaded starts: make its process and go to its entry
/// point. A program that can't start ends with a message and exit code 1.
/// At the session's first start, the boot's work comes first (boot.rs),
/// and a RunOnce command that can't start makes way for the next.
fn start(cpu: &mut Cpu) {
    if cpu.bus.win32.pending.is_none() {
        return;
    }
    let (psp, rm_stack, a20, cr4) = (cpu.current_psp, (cpu.ss(), cpu.sp()), cpu.bus.a20(), cpu.cr4);
    let win32 = &mut cpu.bus.win32;
    let first = win32.processes.is_empty();
    win32.psp = psp;
    win32.rm_stack = rm_stack;
    win32.a20 = a20;
    win32.cr4 = cr4;
    *win32.pm_cr4 = cr4;
    version::start(win32);
    nls::start(win32);
    if first {
        screen::log_depth_fallback(cpu);
        cpu.bus.joystick.windows_starts();
    }
    dll_files::sync(&mut cpu.bus);
    dll_files::show_fonts(&mut cpu.bus);
    directories::session_starts(&mut cpu.bus.win32);
    boot::session_starts(cpu);
    // Windows sets the keyboard's typematic rate from its own settings,
    // which it reads from the registry and WIN.INI as it starts: when
    // the first program does.
    if first {
        user32::sysparams::read_keyboard_settings(cpu);
    }
    user32::sysparams::program_keyboard(cpu);
    loop {
        let Some(program) = cpu.bus.win32.pending.take() else {
            return;
        };
        let command = boot::starts_command(cpu);
        let tag = if program.win16 { "W16" } else { "W32" };
        match start_program(cpu, program) {
            Ok(pid) => {
                // DOS gets the exit code of the program it started, not
                // a RunOnce command's.
                if !command {
                    cpu.bus.win32.root = pid;
                }
                cpu.bus.set_a20(true);
                thread::reschedule(cpu);
                show_desktop_for(cpu, pid);
                return;
            }
            Err(message) if command => {
                cpu.bus.log_string(&format!("[W32] Boot: {}", message));
                if !boot::next(cpu) {
                    // Only RunOnce commands were left after a restart,
                    // and none of them could start: back to DOS.
                    release_session(cpu);
                    let code = cpu.bus.win32.exit_code;
                    cpu.set_ax(0x4C00 | (code & 0xFF) as u16);
                    cpu.set_ip(EXIT);
                    return;
                }
            }
            Err(message) => {
                cpu.bus.log_string(&format!("[{}] {}", tag, message));
                say(cpu, &message);
                if let Some(pool) = cpu.bus.win32.pool.take() {
                    pool.release(&mut cpu.bus);
                }
                cpu.set_ax(0x4C01);
                cpu.set_ip(EXIT);
                return;
            }
        }
    }
}

/// How long a program for the GUI subsystem runs without a window before
/// the desktop comes on the screen, in emulated microseconds
/// (`show_desktop_for`).
const DESKTOP_AFTER: u64 = 1_000_000;

/// The W32 section's version since which it has `Process::desktop_at`.
pub(crate) const DESKTOP_SAVED: u16 = 197;

/// The first version of the W32 section with the calls that wait for a
/// serial port's events and for the machine's addresses to change, and the
/// arguments of I/O completion routines.
pub(crate) const IO_WAITS_SAVED: u16 = 271;

/// Put the desktop on the screen one second after the program `pid`
/// started, if it is a program for the GUI subsystem and nothing brought
/// the desktop up before: a window, a DC of the screen or a DirectDraw
/// surface in video memory does so at once. A GUI program that works for
/// a while before it shows its first window leaves the desktop on the
/// screen meanwhile, as on Windows 98 SE
/// (fixtures/probe-desktop-before-window): Etherlords II builds its maps'
/// caches for a minute on its first start (#4117). The desktop then stays
/// while a GUI program runs that no program with a console was started
/// after (`gui_keeps_desktop`).
///
/// Windows has the desktop there from the start. Here the DOS prompt is
/// on the screen until then, and the mode set clears it, so a program
/// that does its work and ends without a window, such as REGEDIT /s,
/// leaves the prompt's text as it is. The built-in Windows has no console
/// window either: a console is the DOS screen, which a program that has
/// one keeps (`Win32::desktop_waits`). When it is gone, the second starts
/// again (`text_screen_free`).
pub(crate) fn show_desktop_for(cpu: &mut Cpu, pid: u32) {
    let at = cpu.bus.clock.now_micros() + DESKTOP_AFTER;
    // Every program but a console one has an input idle event
    // (`create_process_from`). The Win16 process is one for all tasks.
    if let Some(p) = cpu.bus.win32.processes.iter_mut().find(|p| p.id == pid)
        && p.idle_event.is_some()
        && *p.desktop_at == 0
    {
        *p.desktop_at = at;
        cpu.bus.reschedule_timers();
    }
}

/// A program got a console that it shows (`shows_console`), the DOS
/// screen: a desktop that only shows
/// its background leaves it (`paint::leave_bare_desktop`), and comes back
/// a second after the console is gone, if a GUI program without one still
/// waits for its first window.
pub(crate) fn console_attached(cpu: &mut Cpu) {
    user32::paint::leave_bare_desktop(cpu, 0);
}

/// A console or a DOS program, which had the text screen, is gone. The
/// desktop waits a second from now (`show_desktop_for`): a program that
/// only ran a tool and ends leaves the tool's text at the prompt, and one
/// that runs several has no mode set between them.
pub(crate) fn text_screen_free(cpu: &mut Cpu) {
    let at = cpu.bus.clock.now_micros() + DESKTOP_AFTER;
    for p in &mut cpu.bus.win32.processes {
        if p.idle_event.is_some() {
            *p.desktop_at = at.max(*p.desktop_at);
        }
    }
    cpu.bus.reschedule_timers();
}

/// Whether the desktop's time has come at `now` (`show_desktop_for`).
fn desktop_due(win32: &Win32, now: u64) -> bool {
    win32.desktop_waits().is_some_and(|due| due <= now)
}

/// The desktop goes on the screen if its time came.
fn desktop_tick(cpu: &mut Cpu) {
    if !desktop_due(&cpu.bus.win32, cpu.bus.clock.now_micros()) {
        return;
    }
    // The desktop's painting reaches the programs' memory through their
    // page tables, as after a DOS program (`dosvm::ended`).
    let saved = cpu.bus.guest_paging.take();
    cpu.bus.guest_paging = Some(cpu.guest_paging(true));
    user32::paint::ensure_desktop(cpu);
    cpu.bus.guest_paging = saved;
}

/// Whether a program for the GUI subsystem other than `ending` (0 for
/// none) keeps the desktop on the screen, windows or none
/// (`show_desktop_for`, `Win32::keeps_desktop`). One that a program with
/// a console was started after doesn't: the console has the screen.
pub(crate) fn gui_keeps_desktop(cpu: &Cpu, ending: u32) -> bool {
    let win32 = &cpu.bus.win32;
    (win32.without_console()).any(|p| p.id != ending && win32.keeps_desktop(p))
}

/// Whether the program `p` has a console that it shows: the DOS screen.
/// A setup may start a console tool with SW_HIDE (STARTF_USESHOWWINDOW),
/// and the built-in Windows then leaves the screen to the desktop, which
/// is a choice of ours. Only SW_HIDE does so. The console is hidden for
/// all the programs that share it, as the oldest of them was started.
pub(crate) fn shows_console(win32: &Win32, p: &Process) -> bool {
    let Some(console) = p.console.0 else {
        return false;
    };
    let first = (win32.processes.iter()).find(|q| q.console.0 == Some(console));
    first.is_none_or(|q| kernel32::startup_show(&q.startup) != Some(SW_HIDE))
}

/// Whether the running program shows its console (`shows_console`).
pub(crate) fn running_shows_console(cpu: &Cpu) -> bool {
    let win32 = &cpu.bus.win32;
    (win32.processes.get(win32.running)).is_some_and(|p| shows_console(win32, p))
}

/// ShowWindow's command that hides a window.
const SW_HIDE: u16 = 0;

/// The command line `program` starts with: its own, or the PSP's, which
/// DOS has written by now. A Windows 3.1 program gets its path and the
/// tail, of which only the tail is its command line
/// (`win16::task::start`). An InstallShield engine that DOS started in
/// its launcher's place gets the launcher's command tail before its own
/// arguments (`launcher`).
fn command_line(cpu: &mut Cpu, program: &boot::Program) -> String {
    match (&program.line, &*program.engine_arguments) {
        (Some(line), _) => line.clone(),
        (None, Some(arguments)) => {
            let tail = loader::dos_command_tail(cpu);
            let arguments = launcher::own_first(&tail, arguments.clone());
            format!("{} {}", program.path, arguments)
        }
        (None, None) if program.win16 => {
            format!("{}{}", program.path, loader::dos_command_tail(cpu))
        }
        (None, None) => loader::dos_command_line(cpu, &program.path, None),
    }
}

/// Start `program` as the session's process, with DOS's environment and
/// the variables Windows 98 SE adds to it (`boot::with_boot_variables`):
/// its process id, or a message for the user.
fn start_program(cpu: &mut Cpu, mut program: boot::Program) -> Result<u32, String> {
    // A Windows 3.1 program that DOS started has its path in 8.3 names,
    // for GetModuleFileName too (fixtures/probe-dos-command-line).
    if program.win16 && program.line.is_none() {
        program.path = short_path(cpu, &program.path);
    }
    let environment = boot::with_boot_variables(dos_environment(cpu, cpu.current_psp));
    dosvm::set_system_environment(cpu, &environment);
    let line = command_line(cpu, &program);
    let by_dos = program.line.is_none() && program.engine_arguments.is_none();
    let mut path = program.path;
    if program.win16 {
        crate::win16::task::start(cpu, &path, &line, environment)?;
        return Ok(cpu.bus.win32.win16.pid);
    }
    // Windows' loader finds the program's DLLs by their long names, as
    // LoadLibraryA does (a long-name call, `stubs::call`): on a disk image
    // too, where DOS would cut a name to 8.3.
    let was = cpu.bus.disk.set_long_name_call(true);
    if by_dos {
        path = loader::dos_module_path(cpu, path);
    }
    // DOS's handles 0 to 2 that a command line sent to a file: Windows 98
    // SE gives a GUI program started from a DOS box a standard handle for
    // each, and none for those on the console (the probe's `redir` run in
    // fixtures/probe-gui-std-handles). A console program gets DOS's
    // handles anyway.
    let psp = cpu.current_psp;
    let std = [0u16, 1, 2].map(|handle| {
        let sft = dos(cpu, |cpu| crate::dos_files::sft_of(&mut cpu.bus, psp, handle))?;
        if cpu.bus.disk.handle_device(sft).is_some() {
            return None;
        }
        Some(cpu.bus.win32.objects.add(object::Kind::Dos { handle }, None))
    });
    let created = create_process(
        cpu,
        &path,
        &line,
        environment,
        Vec::new(),
        std,
        Vec::new(),
        false,
    );
    // The process holds its own references to them.
    for id in std.into_iter().flatten() {
        cpu.bus.win32.objects.release(id);
    }
    cpu.bus.disk.set_long_name_call(was);
    Ok(created?.process.1)
}

/// What `create_process` made: the process's object and id, and its main
/// thread's.
pub struct Created {
    pub process: (u32, u32),
    pub thread: (u32, u32),
}

/// Make a process of the program at `path`, with the command line `line`
/// and the environment `environment`, and its main thread, ready to run
/// or suspended. It inherits the handles `inherited`, as (handle,
/// object). Its standard input, output and error are the objects `std`
/// names, by the handles it inherited of them where it did. For each that
/// `std` leaves out, a console program has DOS's handle 0, 1 or 2, and a
/// GUI program none. `startup` is what GetStartupInfoA gives it. Fails
/// with a message for the user.
#[allow(clippy::too_many_arguments)]
fn create_process(
    cpu: &mut Cpu,
    path: &str,
    line: &str,
    environment: Vec<String>,
    inherited: Vec<(u32, u32)>,
    std: [Option<u32>; 3],
    startup: Vec<u8>,
    suspended: bool,
) -> Result<Created, String> {
    let file = cpu
        .read_module_file(path)
        .ok_or_else(|| format!("{} can't be read.", path))?;
    create_process_from(
        cpu,
        path,
        line,
        &file,
        environment,
        inherited,
        std,
        startup,
        suspended,
        false,
        ConsoleLaunch::Inherit(0, None),
    )
}

/// The program or DLL file `file`, read from `path`, as the game fixes for
/// it patch it before it loads, or None when none applies.
fn patch_at_load(bus: &mut crate::bus::Bus, path: &str, file: &[u8]) -> Option<Vec<u8>> {
    if !bus.game_fixes {
        return None;
    }
    let (fixes, patched) =
        crate::game_fixes::patch_win32(path, file, |fix| bus.game_fix_enabled(fix))?;
    for fix in fixes {
        bus.game_fix_applied(fix.name);
        bus.log_string(&format!(
            "[game fix] {}: {} ({}): {} patched as it loads",
            fix.name, fix.game, fix.reason, path
        ));
    }
    Some(patched)
}

/// The fix of `game_fixes::Kind::Win32ProgramAfterDecrypt` for the program
/// file `file`, read from `path` and loaded at `image_base`, that waits for
/// the program's code: None when no fix is for it, or the fix's code isn't
/// in one section of the file.
fn decrypted_fix_at_load(
    cpu: &mut Cpu,
    path: &str,
    file: &[u8],
    image_base: u32,
) -> Option<DecryptedFix> {
    if !cpu.bus.game_fixes {
        return None;
    }
    let bus = &cpu.bus;
    let (fix, code) =
        crate::game_fixes::decrypted_fix(path, file.len(), |fix| bus.game_fix_enabled(fix))?;
    let span = crate::game_fixes::code_span(code);
    let headers = rust_dos_pe::Headers::parse(file).ok()?;
    let section = headers.sections.iter().find(|s| {
        let start = s.rva as usize;
        start <= span.start && span.end <= start + s.mapped_size() as usize
    });
    let Some(section) = section else {
        cpu.bus.log_string(&format!(
            "[game fix] {}: {} isn't the game's: its sections don't hold the code",
            fix.name, path
        ));
        return None;
    };
    let start = image_base.wrapping_add(section.rva);
    Some(DecryptedFix {
        name: fix.name,
        section: start..start.wrapping_add(section.mapped_size()),
        checks_left: crate::game_fixes::DECRYPTED_CHECKS,
    })
}

/// A call of the built-in DLLs, with its return address at `esp`, by the
/// running process, which has a fix waiting for its code
/// (`Process::decrypted_fix`). A call from the section that holds the
/// code comes from code the protection has decrypted: the fix's pieces
/// are checked, and with all of them as the game shipped them, its
/// patches are written, through the process's tables, as the loader
/// writes an image, so read-only pages take them and the decoded
/// instructions of those pages go. A check that fails counts towards
/// the fix giving up. Calls from elsewhere, such as the protection's
/// code, are left alone.
pub(crate) fn decrypted_fix_call(cpu: &mut Cpu, esp: u32) {
    let Some(caller) = peek_32(cpu, esp) else {
        return;
    };
    let Some(pending) = running(cpu).and_then(|p| p.decrypted_fix.clone()) else {
        return;
    };
    if !pending.section.contains(&caller) {
        return;
    }
    let Some(fix) = crate::game_fixes::by_name(pending.name) else {
        return;
    };
    let crate::game_fixes::Kind::Win32ProgramAfterDecrypt { code, .. } = fix.kind else {
        return;
    };
    let shipped = with_process(cpu, |process, bus| {
        let base = process.image_base;
        let memory = &process.memory;
        let shipped = crate::game_fixes::code_is_shipped(code, |at, buf| {
            memory
                .read(bus, base.wrapping_add(at as u32), buf)
                .is_some()
        });
        if shipped {
            for (old, new) in code.patches {
                memory.write(bus, base.wrapping_add(old.at as u32), new);
            }
            process.decrypted_fix = None;
        } else if let Some(pending) = process.decrypted_fix.as_mut() {
            pending.checks_left -= 1;
            if pending.checks_left == 0 {
                process.decrypted_fix = None;
            }
        }
        shipped
    });
    let path = running(cpu).map_or(String::new(), |p| p.path.clone());
    if shipped {
        cpu.bus.game_fix_applied(fix.name);
        cpu.bus.log_string(&format!(
            "[game fix] {}: {} ({}): {} patched in memory",
            fix.name, fix.game, fix.reason, path
        ));
    } else if pending.checks_left == 1 {
        cpu.bus.log_string(&format!(
            "[game fix] {}: {}'s code isn't the game's after {} checks: left as it is",
            fix.name,
            path,
            crate::game_fixes::DECRYPTED_CHECKS
        ));
    }
}

/// The shims the program file `file`, read from `path`, gets: those of
/// the `windows_shims` setting and of the game fixes for it. `win16` says
/// whether it is the Win16 process, whose tasks the shims checked on a
/// task go to (`Shim::is_task_only`).
fn shims_at_load(cpu: &mut Cpu, path: &str, file: &[u8], win16: bool) -> shims::Shims {
    let all = cpu.bus.win32.shims;
    let finder = if win16 {
        ShimFinder::Win16Process
    } else {
        ShimFinder::Win32
    };
    let names = finder.names(all);
    if !names.is_empty() {
        let set = shims::name_of(all).unwrap_or("?");
        cpu.bus.log_string(&format!("[W32] windows_shims={}: {} gets {}", set, path, names));
    }
    if cpu.bus.win32.window_timers == crate::config::WindowTimers::Win98 {
        cpu.bus.log_string(&format!(
            "[W32] window_timers=win98: {path}'s window timers come at Windows 98's ticks"
        ));
    }
    all.union(fixed_shims(cpu, path, file.len(), finder))
}

impl Win32 {
    /// How many window timers the programs have, for the tests.
    #[doc(hidden)]
    pub fn window_timer_count(&self) -> usize {
        self.user.timers.len()
    }
}

/// Whether the window timers of the thread `tid` come each after its own
/// period, as in rust-dos 1.11: the setting `window_timers` says so, or its
/// program has the shim `FastWindowTimers`.
pub(crate) fn has_fast_window_timers(win32: &Win32, tid: u32) -> bool {
    win32.window_timers == crate::config::WindowTimers::Fast
        || thread_has_shim(win32, tid, shims::Shim::FastWindowTimers)
}

/// Whether the thread `tid` finds the shim `shim`: its process has it, or
/// it is a Win16 task that has it, as a game fix gives it to one task.
fn thread_has_shim(win32: &Win32, tid: u32, shim: shims::Shim) -> bool {
    crate::win16::thread_has_task_shim(win32, tid, shim)
        || win32
            .processes
            .iter()
            .any(|p| p.shims.has(shim) && p.threads.iter().any(|t| t.id == tid))
}

/// What a set of shims is given to, which decides the shims of it that
/// change what a program finds, and so those the log names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShimFinder {
    /// A Win32 process: those checked on the process, not those checked
    /// on a Win16 task alone.
    Win32,
    /// The Win16 process: all of them, those checked on the process for
    /// it and the others for its tasks, which start with its shims.
    Win16Process,
    /// A Win16 task: only those checked on the task. The others are
    /// checked on the Win16 process, whose shims are the setting's.
    Win16Task,
}

impl ShimFinder {
    /// Whether `shim` changes what this one finds.
    fn finds(self, shim: shims::Shim) -> bool {
        match self {
            ShimFinder::Win32 => !shim.is_task_only(),
            ShimFinder::Win16Process => true,
            ShimFinder::Win16Task => shim.is_for_tasks(),
        }
    }

    /// The shims of `set` that this one finds, for the log.
    fn names(self, set: shims::Shims) -> String {
        let names: Vec<_> = set
            .iter()
            .filter(|&s| self.finds(s))
            .map(|s| s.describe())
            .collect();
        names.join(", ")
    }
}

/// The shims the game fixes give the program file of `size` bytes at
/// `path`, which `finder` gets, each fix logged with the shims of it
/// that change what `finder` finds.
pub(crate) fn fixed_shims(
    cpu: &mut Cpu,
    path: &str,
    size: usize,
    finder: ShimFinder,
) -> shims::Shims {
    let mut all = shims::Shims::NONE;
    if !cpu.bus.game_fixes {
        return all;
    }
    let bus = &cpu.bus;
    let found = crate::game_fixes::win32_shims(path, size, |fix| bus.game_fix_enabled(fix));
    for (fix, set) in found {
        all = all.union(set);
        let names = finder.names(set);
        if names.is_empty() {
            continue;
        }
        cpu.bus.game_fix_applied(fix.name);
        cpu.bus.log_string(&format!(
            "[game fix] {}: {} ({}): {} gets {}",
            fix.name,
            fix.game,
            fix.reason,
            path,
            names
        ));
    }
    all
}

/// How the process starts, with the parent's pointer to the optional
/// STARTUPINFOA console title.
pub(crate) enum ConsoleLaunch<'a> {
    Inherit(u32, Option<&'a str>),
    Allocate(u32, &'a str),
    Detached(u32),
}

/// `create_process` with the program's file `file`, read already (or
/// made, as the Win16 process's is, which `win16` says: its memory
/// keeps Windows 3.1's VMM's place free, `loader::WIN31_VMM`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_process_from(
    cpu: &mut Cpu,
    path: &str,
    line: &str,
    file: &[u8],
    environment: Vec<String>,
    inherited: Vec<(u32, u32)>,
    std: [Option<u32>; 3],
    startup: Vec<u8>,
    suspended: bool,
    win16: bool,
    console_launch: ConsoleLaunch<'_>,
) -> Result<Created, String> {
    cpu.guest_runs();
    if cpu.bus.win32.pool.is_none() {
        cpu.bus.win32.pool = memory::Pool::take(&mut cpu.bus, loader::MIN_MEMORY);
        // A new session, which hasn't had its hint about paging.
        cpu.bus.win32.paging_hint = memory_hint::Paging::default();
    }
    // A program whose file a game fix patches as it loads (`game_fixes`:
    // Test Drive 4's race camera). A Win16 program's fixes are its task's
    // (`win16::task`).
    if !win16 {
        cpu.bus.log_listed_misses(crate::game_fixes::Start::Win32, path, file);
    }
    let patched = patch_at_load(&mut cpu.bus, path, file);
    let file = patched.as_deref().unwrap_or(file);
    let console = rust_dos_pe::Headers::parse(file)
        .is_ok_and(|h| h.subsystem == rust_dos_pe::SUBSYSTEM_CONSOLE);
    let titled_console = console && !win16 && !matches!(console_launch, ConsoleLaunch::Detached(_));
    let title_at = match console_launch {
        ConsoleLaunch::Inherit(at, _)
        | ConsoleLaunch::Allocate(at, _)
        | ConsoleLaunch::Detached(at) => at,
    };
    let title = if !win16 && title_at != 0 {
        let title = cpu.bus.guest_read_asciiz(title_at, kernel32::console::STARTUP_TITLE_CAPACITY);
        if cpu.bus.guest_faulted() {
            return Err("The console title could not be read.".into());
        }
        Some(title)
    } else {
        None
    };
    if !win16 {
        crate::wrappers::program_starts(&mut cpu.bus, path);
    }
    let loaded = loader::load(cpu, path, line, file, environment, win16)?;
    let mut process = loaded.process;
    process.console_startup_title.0 = title;
    // A program that a game fix gives an older Windows's behaviours
    // (Lunicus's, Win32s's).
    *process.shims = shims_at_load(cpu, path, file, win16);
    // A program whose code a game fix patches once a copy protection has
    // decrypted it (Carmageddon II's, under SafeDisc).
    process.decrypted_fix = decrypted_fix_at_load(cpu, path, file, process.image_base);
    // It starts in the current directories of the program that starts
    // it, which DOS has.
    process.directories.0 = Some(directories::Directories::now(cpu));
    process.priority_class = 0x20;
    process.startup = startup;
    let return_address = stub_tables::fixed_address(0, kernel32::PROCESS_RETURN);
    // Windows 98 SE enters a PE program with ESP 452 bytes below the
    // stack base. Keep our return address at ESP. Without that room,
    // Comanche Gold writes across the top into a DirectDraw object.
    // See fixtures/probe-win98-entry-stack.
    let entry_size = if !win16 && version::current(cpu) == version::WindowsVersion::Win98Se {
        452
    } else {
        4
    };
    let esp = loaded.stack_top - entry_size;
    process.memory.write_32(&mut cpu.bus, esp, return_address);
    cpu.bus.log_string(&format!(
        "[W32] Started {} at {:08X}, image at {:08X}, {} KB of memory left",
        process.name,
        loaded.entry,
        process.image_base,
        cpu.bus.win32.pool.as_ref().map_or(0, |p| p.available()) / 1024
    ));
    let win32 = &mut cpu.bus.win32;
    process.id = win32.new_id();
    let tid = win32.new_id();
    let objects = &mut win32.objects;
    process.object = objects.add(
        object::Kind::Process {
            id: process.id,
            exit_code: None,
        },
        None,
    );
    // As in Wine, every program but a console one gets an input idle
    // event.
    if !console {
        let idle = object::Kind::Event {
            manual: true,
            signaled: false,
        };
        process.idle_event = Some(objects.add(idle, None));
    }
    for (handle, id) in inherited {
        if process.handles.add_at(handle, id) {
            objects.hold(id);
        }
    }
    // A GUI program takes a console handle only if DOS gave it one or
    // STARTF_USESTDHANDLES says to. Where it has none, GetStdHandle
    // fails for it. A console program and the Win16 process fall back
    // to DOS's handle (fixtures/probe-gui-std-handles).
    let explicit = kernel32::gives_std_handles(&process.startup);
    let given = console || win16 || process.startup.is_empty() || explicit;
    // Windows 98 SE passes redirected pipes even to a GUI child without
    // STARTF_USESTDHANDLES. Use the exact handle when inherited, since
    // two handles can refer to the same writer. Otherwise each stream
    // gets a fresh handle, even when both were the same in the parent
    // (fixtures/probe-win98-pipe). Look up all three before allocating
    // any new handles, which could reuse the original numbers.
    let inherited_pipe = [0, 1, 2].map(|i| {
        let id = std[i]?;
        if !kernel32::pipe::is_pipe(objects, id) {
            return None;
        }
        let h = if explicit {
            kernel32::startup_handle(&process.startup, i)
        } else {
            win32.processes.get(win32.running)?.std[i]
        };
        (process.handles.of(h) == Some(id)).then_some(h)
    });
    process.std = [0, 1, 2].map(|i: u16| match std[i as usize] {
        Some(id) if kernel32::pipe::is_pipe(objects, id) => {
            inherited_pipe[i as usize].unwrap_or_else(|| {
                objects.hold(id);
                process.handles.add(id)
            })
        }
        Some(id) if given => {
            let found = process.handles.iter().find(|&(_, o)| o == id);
            if let Some((handle, _)) = found {
                return handle;
            }
            objects.hold(id);
            process.handles.add(id)
        }
        _ if titled_console || win16 => {
            let id = objects.add(object::Kind::Dos { handle: i }, None);
            process.handles.add(id)
        }
        _ => 0,
    });
    // The built-in DLLs' variables, which the standard handles go in.
    if stubs::init_process(&mut cpu.bus, &mut process).is_none() {
        let objects = &mut cpu.bus.win32.objects;
        for (_, id) in process.handles.iter() {
            objects.release(id);
        }
        objects.release(process.object);
        if let Some(idle) = process.idle_event {
            objects.release(idle);
        }
        process.memory.release(&mut cpu.bus);
        return Err(format!(
            "There isn't enough extended memory to run {}.",
            process.name
        ));
    }
    let win32 = &mut cpu.bus.win32;
    let objects = &mut win32.objects;
    if titled_console {
        let title = process.console_startup_title.0.clone().unwrap_or_else(|| {
            let name = match console_launch {
                ConsoleLaunch::Inherit(_, Some(name)) | ConsoleLaunch::Allocate(_, name) => {
                    name.rsplit(['\\', '/', ':']).next().unwrap_or(name)
                }
                _ => &process.name,
            };
            kernel32::console::default_title(name, nls::of(win32.os_locale).oem())
        });
        let inherited = match console_launch {
            ConsoleLaunch::Inherit(..) => win32
                .processes
                .get(win32.running)
                .and_then(|parent| parent.console.0),
            _ => None,
        };
        let console = if let Some(id) = inherited {
            process.pending_console_title.0 = Some(title);
            objects.hold(id);
            id
        } else {
            objects.add(object::Kind::Console { title }, None)
        };
        process.console.0 = Some(console);
        *process.console_initialized = true;
    }
    // KERNEL32's process start sets the inherited console's title and
    // runs the DLLs' entry points before the program's entry point in EAX.
    let attach =
        process.pending_console_title.0.is_some() || process.modules.iter().any(|m| m.entry != 0);
    let mut ctx = Context {
        eip: if attach {
            kernel32::process_start_address()
        } else {
            loaded.entry
        },
        eflags: 0x0202,
        ..Context::default()
    };
    ctx.gpr[0] = loaded.entry;
    ctx.gpr[ESP] = esp;
    ctx.seg = [
        system::DATA3,
        system::CODE3,
        system::DATA3,
        system::DATA3,
        system::TIB3,
        0,
    ];
    let thread_object = objects.add(
        object::Kind::Thread {
            id: tid,
            exit_code: None,
        },
        None,
    );
    process.threads.push(thread::Thread {
        id: tid,
        object: thread_object,
        tib: process.tib,
        selector: system::TIB3,
        stack: loaded.stack,
        ctx,
        suspended: suspended as u32,
        ..thread::Thread::default()
    });
    let created = Created {
        process: (process.object, process.id),
        thread: (thread_object, tid),
    };
    win32.processes.push(process);
    // The thread that made it may have run alone: it has a turn to end
    // now.
    thread::arm_turn(cpu);
    Ok(created)
}

/// The environment of the DOS process `psp`, as "NAME=value" strings.
fn dos_environment(cpu: &mut Cpu, psp: u16) -> Vec<String> {
    let segment = cpu.bus.read_16(psp as usize * 16 + 0x2C) as usize;
    let mut strings = Vec::new();
    if segment == 0 {
        return strings;
    }
    let mut at = segment * 16;
    // An environment is at most 32 KB.
    let end = at + 0x8000;
    while at < end {
        let bytes: Vec<u8> = (at..end)
            .map(|a| cpu.bus.read_8(a))
            .take_while(|&b| b != 0)
            .collect();
        if bytes.is_empty() {
            break;
        }
        at += bytes.len() + 1;
        strings.push(crate::dosstr::from_bytes(&bytes));
    }
    strings
}

/// The name and value of an environment string, "NAME=value", split at
/// its first "=" after the first character: a name can start with one, as
/// the current directory of each drive does ("=C:=C:\GAMES").
fn split_variable(entry: &str) -> Option<(&str, &str)> {
    let (at, _) = entry.char_indices().skip(1).find(|&(_, c)| c == '=')?;
    Some((&entry[..at], &entry[at + 1..]))
}

/// The value of the variable `name` among the environment strings
/// `environment`, its name's case ignored.
fn variable_value<'a>(environment: &'a [String], name: &str) -> Option<&'a str> {
    environment.iter().find_map(|entry| {
        let (n, value) = split_variable(entry)?;
        n.eq_ignore_ascii_case(name).then_some(value)
    })
}

/// A windowless child left waiting on an event after the program DOS
/// started has gone. Offer the user a way out of the empty desktop, but
/// leave the program running until asked. QuickTime 5's registry watcher
/// waits half an hour here. A hidden window still belongs to a program
/// that may have work to do, as does a display held without a window.
pub fn waiting_child(cpu: &Cpu) -> Option<(u32, &str)> {
    let w = &cpu.bus.win32;
    let [p] = w.processes.as_slice() else {
        return None;
    };
    if p.id == w.root
        || p.current.is_some()
        || !w.user.desktop
        || !w.keeps_desktop(p)
        || boot::starts_command(cpu)
        || dosvm::has_program(w)
        || w.glide_open()
        || w.ddraw.display.mode.0 != 0
    {
        return None;
    }
    let [thread] = p.threads.as_slice() else {
        return None;
    };
    let wait = thread.wait.as_ref()?;
    let [event] = wait.objects.as_slice() else {
        return None;
    };
    // Keep short waits and programs handling input out of the hint.
    let now = cpu.bus.clock.now_micros();
    if wait.queue.is_some()
        || wait.deadline.is_some_and(|at| at.saturating_sub(now) < 60_000_000)
        || !matches!(
            w.objects.get(*event)?.kind,
            object::Kind::Event { signaled: false, .. }
        )
        || w.user.windows.iter().skip(1).any(Option::is_some)
        || ddraw::display::holds_surfaces(cpu, 0)
    {
        return None;
    }
    Some((p.id, &p.name))
}

/// Never end a process inside an interrupt. The idle loop checks again
/// once interrupts have returned and any ready thread can run.
pub fn stop_waiting_child(cpu: &mut Cpu, pid: u32) {
    cpu.bus.win32.stop_child = Some(pid);
}

/// End the running process with exit code `code`: its threads end, its
/// handles close and its memory goes back to the pool. Another process's
/// thread runs on; when there is none, back in real mode, the DOS process
/// ends with the exit code of the program it started.
pub(crate) fn exit(cpu: &mut Cpu, code: u32) {
    let index = cpu.bus.win32.running;
    end_process(cpu, index, code);
}

/// End every process but the running one, with exit code 0: the session
/// ends (user32/session.rs).
pub(crate) fn end_others(cpu: &mut Cpu) {
    loop {
        let win32 = &cpu.bus.win32;
        let Some(other) = (0..win32.processes.len()).find(|&i| i != win32.running) else {
            break;
        };
        end_process(cpu, other, 0);
    }
}

/// End the process at `index` with exit code `code`, as `exit`. Whether
/// the running thread goes on: false when it was one of the process's.
fn terminate(cpu: &mut Cpu, index: usize, code: u32) -> bool {
    let running = cpu.bus.win32.running == index;
    end_process(cpu, index, code);
    !running
}

fn end_process(cpu: &mut Cpu, index: usize, code: u32) {
    // The running thread's time up to now is its own, before its process
    // may go and the next thread or the idle loop takes over.
    thread::charge(cpu);
    memory_hint::ended(cpu, index, code);
    if let Some(process) = cpu.bus.win32.processes.get(index) {
        let program = crate::file_trouble::Program::Windows(process.id);
        crate::file_trouble::ended(cpu, program);
    }
    if !remove_process(cpu, index, code) {
        return;
    }
    let win32 = &mut cpu.bus.win32;
    let mut ran = win32.running == index;
    if win32.running > index {
        win32.running -= 1;
    }
    // The Win16 process, if it was there only for the 16-bit calls of
    // the process that ended, goes with it.
    if let Some((k, code)) = crate::win16::flat::unneeded(cpu)
        && remove_process(cpu, k, code)
    {
        let win32 = &mut cpu.bus.win32;
        if !ran && win32.running == k {
            ran = true;
        } else if win32.running > k {
            win32.running -= 1;
        }
    }
    let win32 = &mut cpu.bus.win32;
    if !ran {
        // Another process's thread runs on.
        thread::wake(cpu);
        return;
    }
    win32.running = 0;
    if !win32.processes.is_empty() {
        thread::wake(cpu);
        thread::run_next(cpu);
        return;
    }
    // With no process left, the time until the next program starts is
    // DOS's: the threads' count stops here (`thread::charge`).
    thread::charge(cpu);
    // The last program's loops get their summaries.
    trace::flush(cpu);
    // The breakpoints were the last thread's, which is gone.
    seh::set_debug_registers(cpu, &[0; 6]);
    // The process's page tables went with it.
    system::enter_real(cpu, (ROM_SEG, EXIT), cpu.bus.win32.rm_stack, 0x0202);
    if cpu.state == CpuState::Halted {
        cpu.state = CpuState::Running;
    }
    // The session goes on for the DOS program that runs, which goes on
    // alone, and for those that still wait to start.
    if !dosvm::resume_after_last_process(cpu) && !dosvm::start_after_last_process(cpu) {
        end_session(cpu);
    }
}

/// The session's last program ended, a Windows program or a DOS program
/// one started (`dosvm::ended`): the session's DOS process ends, or the
/// next program of the boot starts in it.
fn end_session(cpu: &mut Cpu) {
    let win32 = &cpu.bus.win32;
    let (code, rm_stack, a20) = (win32.exit_code, win32.rm_stack, win32.a20);
    // DOS has the directories back that it had before the session.
    directories::session_ended(cpu);
    system::enter_real(cpu, (ROM_SEG, EXIT), rm_stack, 0x0202);
    // The session's files are closed before a restart's work, as Windows
    // closes them before it restarts: WININIT.INI's renames and deletes
    // find them closed.
    release_session(cpu);
    // The boot may have a program to start next (boot.rs), which starts
    // as one DOS loaded does.
    if boot::next(cpu) {
        cpu.set_ip(START);
    } else {
        cpu.set_ax(0x4C00 | (code & 0xFF) as u16);
    }
    cpu.bus.set_a20(a20);
}

/// The session's processes are gone: the desktop, memory, files and
/// objects go. The next session is a new start of Windows, whose keyboard
/// and mouse are enabled, whatever EnableHardwareInput was given in this
/// one: a game that ended with them disabled would leave the next program
/// none.
fn release_session(cpu: &mut Cpu) {
    if cpu.bus.win32.user.desktop {
        user32::paint::leave_desktop(cpu);
    }
    last_words(cpu);
    if let Some(pool) = cpu.bus.win32.pool.take() {
        pool.release(&mut cpu.bus);
    }
    object::close_all_files(&mut cpu.bus);
    cpu.bus.win32.objects = object::Objects::default();
    cpu.bus.win32.sections.clear();
    cpu.bus.win32.user.input.hardware_input = Default::default();
}

/// Take the process at `index` away: its threads end with `code`, and
/// its handles, memory and what the DLLs kept for it go. False when
/// there is no such process.
fn remove_process(cpu: &mut Cpu, index: usize, code: u32) -> bool {
    let win32 = &mut cpu.bus.win32;
    let Some(process) = win32.processes.get(index) else {
        return false;
    };
    let (name, threads) = (process.name.clone(), process.threads.len());
    let tids: Vec<u32> = process.threads.iter().map(|t| t.id).collect();
    for i in 0..threads {
        thread::end(cpu, index, i, code);
    }
    let win32 = &mut cpu.bus.win32;
    let process = &mut win32.processes[index];
    let handles: Vec<u32> = process.handles.iter().map(|(_, id)| id).collect();
    let own = process.object;
    for id in handles {
        win32.objects.release(id);
    }
    if let Some(object) = win32.objects.get_mut(own)
        && let object::Kind::Process { exit_code, .. } = &mut object.kind
    {
        *exit_code = Some(code);
    }
    win32.objects.release(own);
    dosvm::children::process_ended(cpu, own);
    let win32 = &mut cpu.bus.win32;
    let process = &mut win32.processes[index];
    // Its idle event goes, as in Wine: a wait for it ends as the
    // process's object is signaled.
    if let Some(idle) = process.idle_event.take() {
        win32.objects.release(idle);
    }
    if process.id == win32.root {
        win32.exit_code = code;
    }
    cpu.bus.log_string(&format!(
        "[W32] {} ended with exit code {:X}",
        name, code
    ));
    // Its memory is no longer shared with the Win16 process's, and its
    // task there ends (flat thunks).
    let pid = cpu.bus.win32.processes[index].id;
    // Its views' files are written while they, and the windows 16-bit
    // code has on them, are there.
    kernel32::process_ending(cpu, pid);
    crate::win16::flat::process_ending(cpu, pid);
    if pid == cpu.bus.win32.win16.pid {
        crate::win16::task::process_ending(cpu, code);
        crate::win16::dos::free_pdbs(cpu);
    }
    let shown = shows_console(&cpu.bus.win32, &cpu.bus.win32.processes[index]);
    let process = cpu.bus.win32.processes.remove(index);
    if let Some(console) = process.console.0 {
        cpu.bus.win32.objects.release(console);
        if shown {
            text_screen_free(cpu);
        }
    }
    // Its views of file mappings go with it.
    cpu.bus.win32.mappings_due = true;
    process.memory.release(&mut cpu.bus);
    cpu.programs.processes_ended += 1;
    // Its locks go, those of a file another process still has open too.
    cpu.bus.disk.release_locks(process.id);
    registry::process_ended(cpu, process.id);
    user32::process_ended(cpu, process.id, &tids);
    gdi32::process_ended(cpu, process.id);
    // The desktop's own mode is set before DirectDraw gives the display
    // back, so that the desktop is put on the screen once.
    user32::sysparams::process_ended(cpu, process.id);
    ole32::process_ended(cpu, process.id, &tids);
    oleaut32::process_ended(cpu, process.id);
    msacm32::process_ended(cpu, process.id);
    d3d8::process_ended(cpu, process.id);
    ddraw::process_ended(cpu, process.id, &tids);
    // With the desktop's mode back, the palette its threads kept goes.
    user32::palette::task_ended(cpu);
    dsound::process_ended(cpu, process.id, &tids);
    dinput::process_ended(cpu, process.id, &tids);
    winmm::process_ended(cpu, process.id, &tids);
    // A built-in DLL's image stays reserved after its last FreeLibrary
    // (`loader::unmap`): this finds Glide's in a process that freed them
    // too, which `modules` no longer lists.
    let had = |base: u32| {
        let region = process.memory.region(base);
        region.is_some_and(|r| r.start == base && r.kind == memory::MEM_IMAGE)
    };
    let had_glide3 = had(glide::DLL3.base);
    let had_glide = had_glide3 || had(glide::DLL.base);
    glide::process_ended(cpu, process.id, had_glide, had_glide3);
    opengl32::process_ended(cpu, process.id);
    dmusic::process_ended(cpu, process.id);
    dshow::process_ended(cpu, process.id);
    shell32::process_ended(cpu, process.id);
    dplayx::process_ended(cpu, process.id);
    wsock32::udp::process_ended(cpu, process.id);
    wininet::process_ended(cpu, process.id);
    dpnet::process_ended(cpu, process.id);
    user32::ddeml::process_ended(cpu, process.id);
    if process.id == cpu.bus.win32.win16.pid {
        crate::win16::dos::release(cpu);
        cpu.bus.win32.win16 = crate::win16::State::default();
        // The font files the programs added stay, without their modules:
        // the next Win16 process can load one of them at the same handle.
        for file in &mut cpu.bus.win32.gdi.font_files {
            file.module = 0;
        }
    }
    true
}

/// Take away the process `pid`, whose threads never ran, when what it
/// was made for can't start (a Win16 program's first task).
pub(crate) fn discard_process(cpu: &mut Cpu, pid: u32) {
    let Some(index) = cpu.bus.win32.processes.iter().position(|p| p.id == pid) else {
        return;
    };
    remove_process(cpu, index, 1);
    let win32 = &mut cpu.bus.win32;
    if win32.running > index {
        win32.running -= 1;
    } else if win32.running == index {
        win32.running = 0;
    }
}

/// End the program because of `what` (where `ctx` says, if it was in the
/// program), saying so on standard error.
pub(crate) fn fatal(cpu: &mut Cpu, what: &str, ctx: Option<&Context>) {
    fatal_with(cpu, what, ctx, FAILED);
}

/// `fatal`, with the exit code `code`.
pub(crate) fn fatal_with(cpu: &mut Cpu, what: &str, ctx: Option<&Context>, code: u32) {
    let name = running(cpu).map_or(String::new(), |p| p.name.clone());
    let place = match ctx {
        Some(ctx) => format!(" at {:04X}:{:08X}", ctx.seg[Seg::CS as usize], ctx.eip),
        None => format!(" at {:04X}:{:08X}", cpu.cs(), cpu.eip()),
    };
    let message = format!("{} ended: {}{}.", name, what, place);
    cpu.bus.log_string(&format!("[W32] {}", message));
    say(cpu, &message);
    exit(cpu, code);
}

/// The 32-bit value at `lin` in the running process's memory, read
/// through its page tables without a page fault: None where no page is
/// there. For what a message or a log line says, which mustn't fault a
/// function that has already ended the process.
fn peek_32(cpu: &Cpu, lin: u32) -> Option<u32> {
    running(cpu)?.memory.read_32(&cpu.bus, lin)
}

/// The page tables the processor has (CR3), for the debugger, whose reads
/// and writes walk them as the processor would and find a page that isn't
/// present missing. None unless paging is on and the built-in Windows has
/// its memory: only then are the tables its own, with its entries for
/// pages that aren't present.
fn debugger_tables(cpu: &Cpu) -> Option<memory::Memory> {
    (cpu.cr0 & crate::cpu::CR0_PG != 0 && cpu.bus.win32.pool.is_some())
        .then(|| memory::Memory::tables(cpu.cr3))
}

/// Whether the processor's tables are the built-in Windows's, where a
/// page of a program's own memory can be in the page file.
pub fn has_page_file(cpu: &Cpu) -> bool {
    debugger_tables(cpu).is_some()
}

/// Where the debugger finds the page at `lin` when the processor's tables
/// don't have it present: in the page file, or in the physical page a
/// PAGE_NOACCESS page keeps. None where the page is present or isn't
/// committed.
pub fn kept_page(cpu: &Cpu, lin: u32) -> Option<Kept> {
    debugger_tables(cpu)?.kept(&cpu.bus, lin)
}

/// Fill `data` from `lin`, whose pages are in the page file, from their
/// contents there: no page fault, and the pages stay where they are.
/// None where a page isn't in the page file or present.
pub fn peek_paged(cpu: &Cpu, lin: u32, data: &mut [u8]) -> Option<()> {
    debugger_tables(cpu)?.read(&cpu.bus, lin, data)
}

/// Write `data` at `lin`, whose pages are in the page file, into their
/// contents there, as the system's own writes do (`Memory::write`): no
/// page fault, the pages stay where they are, and a page of zeros gets a
/// place for its contents, which takes no more of the page file's room
/// than the page had as it was committed. None, with pages before it
/// written, where a page isn't in the page file or present: check with
/// `kept_page` first.
pub fn poke_paged(cpu: &mut Cpu, lin: u32, data: &[u8]) -> Option<()> {
    debugger_tables(cpu)?.write(&mut cpu.bus, lin, data)
}

/// The debugger wrote the present page at `lin`: if it is a view's, its
/// file gets the page as when the program writes there.
pub fn poked(cpu: &mut Cpu, lin: u32) {
    if let Some(memory) = debugger_tables(cpu) {
        let bus = &mut cpu.bus;
        if let Some(phys) = memory.translate(bus, lin) {
            memory.note_written(bus, lin, phys & !(memory::PAGE - 1));
        }
    }
}

/// Whether the page at `lin` is one of a program's own memory, which goes
/// out to the page file and comes back at another physical address: what
/// the debugger keeps by its linear address.
pub fn page_moves(cpu: &Cpu, lin: u32) -> bool {
    debugger_tables(cpu).is_some_and(|m| m.moves(&cpu.bus, lin))
}

/// Whether a process of the built-in Windows has the page tables at
/// `cr3`: the debugger keeps breakpoints and watchpoints by linear address
/// in them while it does.
pub fn tables_live(cpu: &Cpu, cr3: u32) -> bool {
    cr3 != 0 && has_memory(cpu) && cpu.bus.win32.processes.iter().any(|p| p.memory.cr3 == cr3)
}

/// Whether the built-in Windows has its memory: from its session's start
/// to its end.
pub fn has_memory(cpu: &Cpu) -> bool {
    cpu.bus.win32.pool.is_some()
}

/// Fill `data` from `lin` in the page tables at `cr3`, whichever the
/// processor has, for the debugger's watchpoints: from the physical page
/// mapped there or kept by a PAGE_NOACCESS entry, or from the page file.
/// The tables are walked once for each page. The bytes of a page that
/// isn't committed stay as they were, and so do all of them before the
/// built-in Windows has its memory.
pub fn read_in(cpu: &Cpu, cr3: u32, lin: u32, data: &mut [u8]) {
    if has_memory(cpu) {
        memory::Memory::tables(cr3).peek(&cpu.bus, lin, data);
    }
}

/// The pages of the page tables the processor has that are in the page
/// file, as at most `limit` runs, and whether there are more. None before
/// the built-in Windows has its memory, or with paging off.
pub fn paged_ranges(cpu: &Cpu, limit: usize) -> Option<(Vec<PagedRange>, bool)> {
    Some(debugger_tables(cpu)?.paged_ranges(&cpu.bus, limit))
}

/// Whether the running function of a built-in DLL was called from guest
/// code (`loader::GUEST`): its return address, at ESP, is in such a DLL.
fn called_from_guest(cpu: &Cpu) -> bool {
    guest_caller(cpu).is_some()
}

/// The name of the guest code module (`loader::GUEST`) the running
/// function of a built-in DLL was called from, by its return address.
fn guest_caller(cpu: &Cpu) -> Option<String> {
    let caller = peek_32(cpu, cpu.esp())?;
    running(cpu)?
        .modules
        .iter()
        .find(|m| m.flags & loader::GUEST != 0 && caller.wrapping_sub(m.base) < m.size)
        .map(|m| m.name.clone())
}

/// The program called a function a built-in DLL doesn't have yet. When
/// guest code (`loader::GUEST`) calls it, the call fails: it returns 0
/// with ERROR_CALL_NOT_IMPLEMENTED, and its stub pops the arguments.
/// In a state from an older build, the DLL can have the function by now:
/// the call goes on at its stub.
fn missing(cpu: &mut Cpu, index: u32) {
    let (dll, function) = process(cpu)
        .missing
        .get(index as usize)
        .cloned()
        .unwrap_or_default();
    if let Some(stub) = added_since(cpu, &dll, &function) {
        cpu.set_eip(stub);
        return;
    }
    if let Some(result) = not_written(cpu, &dll, &function, 0) {
        cpu.set_eax(result);
        cpu.set_eip(cpu.eip().wrapping_add(TRAP_LEN));
    }
}

/// The stub of `function` (a name, or `#` and an ordinal) of the built-in
/// DLL `dll`, for a program that was bound before the DLL had it. None
/// when the DLL lacks it still, or the process's image has no such stub.
fn added_since(cpu: &Cpu, dll: &str, function: &str) -> Option<u32> {
    let d = stubs::find_dll(dll)?;
    let dll = stubs::DLLS[d];
    let ordinal = function
        .strip_prefix('#')
        .and_then(|n| n.parse::<u16>().ok());
    let i = dll.apis.iter().position(|a| {
        a.ordinal != 0 && ordinal.map_or(a.name == function, |n| a.ordinal == n)
    })?;
    let api = &dll.apis[i];
    if !api.conv.is_trap() || !version::exports(cpu.bus.win32.os, dll.name, api.name) {
        return None;
    }
    let at = stub_tables::address(cpu, d, i);
    let stub = stubs::stub(stubs::id(d, i), api.args, api.conv);
    (process_bytes(cpu, at, stub.len())? == stub).then_some(at)
}

/// A call of `function`, which the built-in DLL `dll` exports but has
/// no code for yet: what a call of a missing function does (`missing`).
/// From guest code the call fails with ERROR_CALL_NOT_IMPLEMENTED and
/// the result is `Some(failed)`, the value the function fails with (0,
/// or E_NOTIMPL for one returning an HRESULT, where 0 is S_OK);
/// otherwise the program ends, saying what it needed, and the result is
/// None. For the handler of such a function in a DLL's table, where it
/// has to be for programs that import it by ordinal
/// (`not_written_handlers`).
fn not_written(cpu: &mut Cpu, dll: &str, function: &str, failed: u32) -> Option<u32> {
    not_written_here(cpu, dll, function, failed, "")
}

/// Say in the log that the program called `function` of the built-in DLL
/// `dll`, which only stands in for the real one and does `what`.
fn log_stand_in(cpu: &mut Cpu, dll: &str, function: &str, what: &str) {
    let caller = peek_32(cpu, cpu.esp()).unwrap_or(0);
    cpu.bus.log_string(&format!(
        "[W32] {dll}'s {function} (called from {caller:08X}) is a stand-in: it {what}"
    ));
}

/// `not_written`, for a function the built-in DLL has under other
/// settings. `hint` goes on the end of the message the program ends with,
/// before its full stop, and names the setting that has the function.
fn not_written_here(
    cpu: &mut Cpu,
    dll: &str,
    function: &str,
    failed: u32,
    hint: &str,
) -> Option<u32> {
    let caller = peek_32(cpu, cpu.esp()).unwrap_or(0);
    if let Some(module) = guest_caller(cpu) {
        let message = format!(
            "[W32] {} called {}'s function {} (from {:08X}), which the built-in \
             Windows doesn't have: it fails",
            module, dll, function, caller
        );
        cpu.bus.log_string(&message);
        set_last_error(cpu, ERROR_CALL_NOT_IMPLEMENTED);
        return Some(failed);
    }
    let message = format!(
        "{} needs {}'s function {} (called from {:08X}), which the built-in \
         Windows doesn't have yet{}.",
        process(cpu).name,
        dll,
        function,
        caller,
        hint
    );
    cpu.bus.log_string(&format!("[W32] {}", message));
    say(cpu, &message);
    exit(cpu, FAILED);
    None
}

/// Say `message` on standard error (DOS's handle 2), as the program it
/// is about ends. If it was the last program for the GUI subsystem, a
/// desktop with no window on it leaves the screen first
/// (`paint::leave_bare_desktop`), so the message is on the text screen
/// and stays there at the prompt after the program. A return to text mode
/// from windows or a game's own mode later clears it, and the end of the
/// session shows it again (`last_words`).
fn say(cpu: &mut Cpu, message: &str) {
    let win32 = &mut cpu.bus.win32;
    let mut ending = 0;
    if let Some(p) = win32.processes.get_mut(win32.running) {
        *p.desktop_at = 0;
        ending = p.id;
    }
    if !gui_keeps_desktop(cpu, ending) {
        user32::paint::leave_bare_desktop(cpu, ending);
    }
    let mut bytes = crate::dosstr::to_bytes(message);
    bytes.extend_from_slice(b"\r\n");
    let on_screen = dos(cpu, |cpu| {
        let on_screen = crate::interrupts::int21::on_screen(cpu, 2);
        let _ = crate::interrupts::int21::write_handle(cpu, 2, &bytes);
        on_screen
    });
    if on_screen {
        cpu.bus.win32.last_words.shown.push(bytes);
    }
}

/// What `say` wrote on the screen in this session, a line each. No state
/// has it: after a load, only what comes from then on is shown again.
#[derive(Clone, Debug, Default)]
struct LastWords {
    /// What no return to text mode has cleared since.
    shown: Vec<Vec<u8>>,
    /// What one has.
    cleared: Vec<Vec<u8>>,
}

impl LastWords {
    /// The text screen was set up again (`screen::set_text_mode`).
    fn cleared(&mut self) {
        self.cleared.append(&mut self.shown);
    }
}

/// At the session's end, with the text screen back, show again what was
/// cleared from it. The host's console has it already.
fn last_words(cpu: &mut Cpu) {
    let words = std::mem::take(&mut cpu.bus.win32.last_words);
    let console = cpu.host_console.take();
    for line in words.cleared {
        dos(cpu, |cpu| crate::video::print_console(cpu, &line));
    }
    cpu.host_console = console;
}

/// Run DOS's code for the program. DOS's tables are in the first
/// megabyte, which the process maps one to one, for the system only below
/// `memory::FIRST_USER_PAGE`, where most of DOS is. So DOS reaches them
/// by their physical addresses, as without paging.
pub(crate) fn dos<T>(cpu: &mut Cpu, f: impl FnOnce(&mut Cpu) -> T) -> T {
    let paging = cpu.bus.guest_paging.take();
    let result = f(cpu);
    cpu.bus.guest_paging = paging;
    result
}

/// Whether the built-in Windows's sound device plays (DirectSound's
/// buffers, WinMM's wave audio), for the host's mixer.
pub fn audio_playing(win32: &Win32) -> bool {
    dsound::device::playing(win32)
}

/// The sound device's samples for the host's frames `first` to `first +
/// frames`, if it plays (dsound/device.rs).
pub fn audio_render(
    bus: &mut crate::bus::Bus,
    first: u64,
    frames: usize,
) -> Option<Vec<(f32, f32)>> {
    dsound::device::render(bus, first, frames)
}

/// When the sound device next needs its tick (a notification, a block
/// done), in PIT ticks after `now`.
pub fn audio_next_event(win32: &Win32, now: u64) -> Option<u64> {
    [
        dsound::next_event(&win32.dsound, now),
        winmm::wave::next_event(&win32.winmm.wave, now),
    ]
    .into_iter()
    .flatten()
    .min()
}

/// DOS ended the process `psp`: the Win32 processes in it, if any, go
/// too.
pub fn process_ended(cpu: &mut Cpu, psp: u16) {
    let win32 = &mut cpu.bus.win32;
    if win32.active() && win32.psp == psp {
        let a20 = win32.a20;
        // What the processes wrote in views of files goes to the files
        // while those are open.
        let ids: Vec<u32> = win32.processes.iter().map(|p| p.id).collect();
        for id in ids {
            kernel32::process_ending(cpu, id);
        }
        // The files of the Win16 tasks still running close, which DOS's
        // end of the process doesn't reach: they are in the tasks' PDBs.
        crate::win16::dos::free_pdbs(cpu);
        let win32 = &mut cpu.bus.win32;
        for process in std::mem::take(&mut win32.processes) {
            process.memory.release(&mut cpu.bus);
            cpu.programs.processes_ended += 1;
            cpu.bus.disk.release_locks(process.id);
            registry::process_ended(cpu, process.id);
        }
        // DirectPlay's objects leave their sessions, which the room would
        // otherwise go on finding, before the objects their players'
        // events are go.
        dplayx::session_ended(cpu);
        dpnet::session_ended(cpu);
        if let Some(pool) = cpu.bus.win32.pool.take() {
            pool.release(&mut cpu.bus);
        }
        object::close_all_files(&mut cpu.bus);
        cpu.bus.win32.objects = object::Objects::default();
        cpu.bus.win32.sections.clear();
        if cpu.bus.win32.user.desktop {
            user32::paint::leave_desktop(cpu);
        }
        last_words(cpu);
        cpu.bus.win32.user = user32::State::default();
        // What it kept is by window handles, which start over.
        cpu.bus.win32.comctl32 = comctl32::State::default();
        cpu.bus.win32.gdi = gdi32::State::default();
        cpu.bus.win32.ole = ole32::State::default();
        cpu.bus.win32.oleaut32 = oleaut32::State::default();
        cpu.bus.win32.ddraw = ddraw::State::default();
        cpu.bus.win32.d3d8 = d3d8::State::default();
        cpu.bus.win32.dsound = dsound::State::default();
        cpu.bus.win32.dinput = dinput::State::default();
        cpu.bus.win32.winmm = winmm::State::default();
        cpu.bus.win32.glide = glide::State::default();
        cpu.bus.win32.opengl32 = opengl32::State::default();
        cpu.bus.win32.shell = shell32::State::default();
        cpu.bus.win32.dde = user32::ddeml::State::default();
        // The DOS programs they started went with the DOS process, and
        // with the one running the real-mode call that ran it. The
        // session would stay active otherwise, and no Windows program
        // could start.
        *cpu.bus.win32.dosvm = dosvm::State::default();
        cpu.bus.win32.real_mode.clear();
        cpu.bus.set_a20(a20);
    }
    cpu.bus.win32.pending = None;
    boot::dos_process_ended(cpu);
    // Started on demand, the built-in Windows goes once its programs
    // have: the machine is plain DOS again (`Win32::shown`).
    dll_files::sync(&mut cpu.bus);
}

/// Put the .reg file `text` into the registry, as a game profile's
/// `<id>.reg` is when the game starts (games.rs).
pub fn import_registry(cpu: &mut Cpu, text: &str) -> Result<(), String> {
    registry::import_file(cpu, text)
}

/// What the trap with id `id` runs, for the disassembler and the
/// profiler. `code16` says the trap is in 16-bit protected-mode code,
/// where the stubs of the Win16 system modules are: their ids number
/// the 16-bit functions apart from the built-in DLLs' (`service`).
pub fn trap_name(id: u32, code16: bool) -> String {
    match id_range(id) {
        IdRange::Function if code16 => crate::win16::trap_name(id),
        IdRange::Function => format!(
            "Win32 {}",
            function_name(id).unwrap_or_else(|| format!("{:06X}h", id))
        ),
        IdRange::Missing(index) => format!("Win32 missing function {}", index),
        IdRange::System => match id {
            ID_START => "Win32 start".to_string(),
            ID_REAL_RETURN => "Win32 real-mode return".to_string(),
            _ if id & SYSTEM_KIND == ID_CALLBACK => {
                format!("Win16 real-mode callback {}", id as u8)
            }
            _ if id & SYSTEM_KIND == ID_IDT => format!("Win32 IDT {:02X}h", id as u8),
            _ => format!("Win32 system trap {:06X}h", id),
        },
        IdRange::Unused => format!("Win32 unused trap {:06X}h", id),
    }
}

crate::state_fields!(Module {
    name,
    base,
    size,
    entry,
    path,
    refs,
    flags,
    deps
});
crate::state_fields!(Process {
    id,
    object,
    name,
    path,
    memory,
    system,
    modules,
    image_base,
    stub_pages,
    missing,
    missing_base,
    handles,
    std,
    threads,
    current,
    idle_stack,
    older_last_error,
    tib,
    command_line,
    tls_template,
    exception_filter,
    stack_reserve,
    fiber_commit,
    fibers,
    tls_used,
    environment,
    heap,
    heaps,
    moveables,
    startup,
    priority_class,
    error_mode,
    subsystem_version,

    dll_tls,
    exiting,
    unloading,
    lz_files,
    idle_event,
    imagehlp,
    parent,
    vfw,
    system_heap,
    directories,
    shims,
    gdi_heap,
    atoms,
    olesvr,
    winsock_block,
    winsock_startups,
    d3dxof,
    d3drm,
    msxml,
    shdocvw,
    ctl3d,
    setupapi,
    console,
    console_initialized,
    console_startup_title,
    pending_console_title,
    desktop_at,
} skip {
    file_apis_oem,
    shfolder_newer,
    cd_pregap,
    older_images,
    decrypted_fix,
});
crate::state_fields!(Win32 {
    pending,
    processes,
    running,
    pool,
    objects,
    psp,
    rm_stack,
    a20,
    cr4,
    pm_cr4,
    real_mode,
    exit_code,
    slice_start,
    preempted,
    calls,
    ids,
    root,
    registry,

    sections,

    long_dirs,
    console_mode,
    user,
    gdi,

    ole,
    ddraw,
    d3d8,
    dsound,
    dinput,
    winmm,
    glide,
    opengl32,
    guids,
    os,
    dmusic,
    dshow,
    comctl32,
    comdlg32,
    shell,
    dplay,
    dde,
    boot,
    win16,
    desktop_depth,
    own_depth,
    own_size,
    os_locale,
    atoms,
    desktop_size,
    wnaspi32,
    oleaut32,
    msacm32,
    comm,
    comm_waits,
    dpnet,
    dosvm,
    directories,
    run_mark,
    winsock_next,
    winsock_sockets,
    wininet,
    uptime,
} skip {
    enabled,
    stop_child,
    on_demand,
    paging_hint,
    guest_dlls,
    guest_replace,
    version,
    depth,
    depth_picked,
    page_file_bytes,
    desktop,
    locale,
    shims,
    window_timers,
    outlines,
    indeo3_dither,
    dll_files,
    trace,
    trace3d,
    wait_due,
    turn_due,
    times,
    written_dr,
    system_clock,
    tlb_stale,
    paging,
    older_images,
    mappings_due,
    call_counts,
    last_stub_page,
    last_words,
});

#[cfg(test)]
mod stub_tests {
    use super::{dos_file_name, stub_is_own_program};

    /// A Windows program whose DOS stub, after a 64-byte MZ header, is
    /// `code`, with its new header right after it.
    fn program(code: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0; 0x40];
        bytes[0..2].copy_from_slice(b"MZ");
        let image = 0x40 + code.len();
        bytes[2..4].copy_from_slice(&((image % 512) as u16).to_le_bytes());
        bytes[4..6].copy_from_slice(&(image.div_ceil(512) as u16).to_le_bytes());
        bytes[8..10].copy_from_slice(&4u16.to_le_bytes());
        bytes[0x3C..0x40].copy_from_slice(&(image as u32).to_le_bytes());
        bytes.extend_from_slice(code);
        bytes.extend_from_slice(b"NE");
        bytes.resize(bytes.len() + 0x40, 0);
        bytes
    }

    /// A stub that says the program needs Windows is the stub of a
    /// Windows program, whatever its size; one of 2 KB or more that
    /// never names Windows is a program of its own.
    #[test]
    fn a_stub_of_2_kb_that_never_names_windows_is_a_program_of_its_own() {
        let message = b"This program requires Microsoft Windows.\r\n$";
        assert!(!stub_is_own_program(&program(message)));
        let mut long_message = message.to_vec();
        long_message.resize(11 * 1024, 0x90);
        assert!(!stub_is_own_program(&program(&long_message)));
        assert!(stub_is_own_program(&program(&[0x90; 2048])));
        assert!(!stub_is_own_program(&program(&[0x90; 2047])));
        // An MZ header that gives the whole file's size: the stub ends at
        // the new header.
        let mut whole = program(&[0x90; 100]);
        let size = whole.len() + 4096;
        whole.resize(size, 0);
        whole[2..4].copy_from_slice(&((size % 512) as u16).to_le_bytes());
        whole[4..6].copy_from_slice(&(size.div_ceil(512) as u16).to_le_bytes());
        assert!(!stub_is_own_program(&whole));
        assert!(!stub_is_own_program(b"MZ"));
    }

    #[test]
    fn the_notice_names_the_file() {
        assert_eq!(dos_file_name("C:\\GAMES\\SETUP.EXE"), "SETUP.EXE");
        assert_eq!(dos_file_name("D:SETUP.EXE"), "SETUP.EXE");
        assert_eq!(dos_file_name("SETUP.EXE"), "SETUP.EXE");
    }
}

#[cfg(test)]
mod shim_finder_tests {
    use super::ShimFinder;
    use super::shims::{Shim, Shims};

    /// Each of the three names only the shims checked on it: a Win16
    /// task's game fix with a shim of the process gets nothing of it.
    #[test]
    fn each_finder_names_the_shims_checked_on_it() {
        let set = Shims::of(&[Shim::Win31GdiHeap, Shim::Win31Version]);
        let (heap, version) = (Shim::Win31GdiHeap.describe(), Shim::Win31Version.describe());
        assert_eq!(ShimFinder::Win32.names(set), heap);
        assert_eq!(ShimFinder::Win16Task.names(set), version);
        assert_eq!(ShimFinder::Win16Process.names(set), format!("{heap}, {version}"));
    }
}

#[cfg(test)]
mod session_tests {
    use super::release_session;
    use crate::cpu::Cpu;
    use crate::video::VideoMode;

    #[test]
    fn only_a_windowless_child_on_a_long_event_wait_gets_the_exit_hint() {
        use super::{Process, thread, user32, waiting_child};

        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        let w = &mut cpu.bus.win32;
        w.user.desktop = true;
        w.user.new_window(Default::default()).unwrap();
        let event = w.objects.add(Default::default(), Some("Stop".into()));
        w.root = 12;
        w.processes.push(Process {
            id: 12,
            name: "HELPER.EXE".into(),
            idle_event: Some(event),
            threads: vec![thread::Thread {
                wait: Some(thread::Wait {
                    objects: vec![event],
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        });
        assert_eq!(waiting_child(&cpu), None, "DOS started it directly");
        cpu.bus.win32.root = 8;
        assert_eq!(waiting_child(&cpu), Some((12, "HELPER.EXE")));
        cpu.bus.win32.glide.owner = 12;
        assert_eq!(waiting_child(&cpu), None, "Glide owns the display");
        cpu.bus.win32.glide.owner = 0;

        let t = &mut cpu.bus.win32.processes[0].threads[0];
        t.wait.as_mut().unwrap().deadline = Some(cpu.bus.clock.now_micros() + 500_000);
        assert_eq!(waiting_child(&cpu), None, "ordinary short wait");
        let w = &mut cpu.bus.win32;
        w.processes[0].threads[0].wait.as_mut().unwrap().deadline = None;
        let hidden = user32::window::Window {
            pid: 12,
            ..Default::default()
        };
        w.user.new_window(hidden).unwrap();
        assert_eq!(waiting_child(&cpu), None, "even a hidden window counts");
    }

    #[test]
    fn release_session_leaves_desktop_and_restores_text_mode() {
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        cpu.bus.win32.user.desktop = true;
        cpu.bus.video_mode = VideoMode::Vesa;

        release_session(&mut cpu);

        assert!(!cpu.bus.win32.user.desktop);
        assert_eq!(cpu.bus.video_mode, VideoMode::Text80x25Color);
    }

    /// A game that ends with the input disabled, such as one that crashes
    /// in play, leaves the next program DOS starts its keyboard and mouse.
    #[test]
    fn the_next_session_starts_with_the_input_enabled() {
        use crate::win32::user32::input::enable_hardware_input;
        let mut cpu = Cpu::new(std::path::PathBuf::from("."));
        assert_eq!(enable_hardware_input(&mut cpu, 0), 1);

        release_session(&mut cpu);

        assert_eq!(enable_hardware_input(&mut cpu, 1), 1);
    }
}
