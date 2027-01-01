//! The built-in DLLs: real PE images the emulator writes into the
//! process's memory, each export a stub of the code below that traps into
//! the function written in Rust. `LoadLibrary`, `GetProcAddress`, programs
//! that read export tables and debuggers see them as any other DLL.
//!
//! ```text
//! GetTickCount:  FE 3E 04 00 00  service trap, function 000004h
//!                C3              ret       (no arguments, or cdecl)
//! Sleep:         FE 3E 05 00 00
//!                C2 04 00        ret 4     (stdcall, one argument)
//! ```
//!
//! A function's id is its DLL's place in `DLLS` and its own in the DLL's
//! table (`id`), in the range of ids `super::API_BITS` sets out. Saved
//! states keep the stubs in memory, so tables are only added to at their
//! ends, which `stub_tables.rs` holds them to.
//!
//! KERNEL32's image has the sizes that Windows' gives in its header, and a
//! section of code that ends where Windows' does and holds the functions
//! it exports (`Shape`), though not at Windows' addresses. Programs
//! measure it: Monaco Grand Prix Racing Simulation 2 didn't look for its
//! CD while the functions it imports were in KERNEL32's first pages.
//!
//! A few functions are x86 code instead (`Conv::Code`), as Windows has
//! them: the code goes after the stubs and vtables, the export points at
//! it, and the function's stub jumps to it. Called many times a frame, a
//! trap runs Rust code that reads its arguments and checks what changed on
//! every call (`dynrec::helpers::win32_call`), where code of the DLL's own
//! is translated with the program's.

use super::{API_BITS, MAX_APIS, MAX_DLLS, TRAP_LEN};
use crate::cpu::Cpu;
use rust_dos_pe as pe;

/// How a function takes its arguments: stdcall functions take them off
/// the stack when they return, cdecl ones leave them to the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conv {
    Stdcall,
    Cdecl,
    /// No return: the stub jumps back to its trap, which runs again (the
    /// idle loop).
    Loop,
    /// The function is this x86 code, which returns to its caller itself.
    /// The DLL's code section has it after the stubs and vtables, its
    /// export points at it, and its stub jumps to it. The `handler` runs
    /// only in a state saved when the function was a trap, whose memory
    /// still has that stub. A function that has been code since it was
    /// added has no such state, and its handler is `never_a_trap`.
    Code(&'static [u8]),
    /// `Code` that reads or writes the DLL's variables at the addresses
    /// its `Fixup`s say.
    CodeVars(&'static [u8], &'static [Fixup]),
}

/// A place in the bytes of a function given as code (`Conv::CodeVars`)
/// that holds the address of one of its DLL's variables: the 4 bytes at
/// `at` hold an offset from the start of the variable `var` (its place in
/// `Dll::vars`), and the image has the variable's address added to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fixup {
    pub at: usize,
    pub var: usize,
}

impl Conv {
    /// The code of a function given as code, and its fixups.
    fn code(self) -> Option<(&'static [u8], &'static [Fixup])> {
        match self {
            Conv::Code(code) => Some((code, &[])),
            Conv::CodeVars(code, fixups) => Some((code, fixups)),
            _ => None,
        }
    }

    /// Whether the function's stub is a trap, not a jump to its code.
    pub fn is_trap(self) -> bool {
        self.code().is_none()
    }
}

/// The handler of a function that has been x86 code (`Conv::Code`) since
/// it was added: its stub has never been a trap, so this doesn't run
/// unless the code section is overwritten with one. The program then ends
/// as for a call of an unknown function.
pub fn never_a_trap(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    super::fatal(cpu, "a trap of a function that is x86 code", None);
    None
}

/// A function's Rust side: the arguments as the program passed them;
/// what it returns in EAX, or None for a function that doesn't return to
/// the program (ExitProcess).
pub type Handler = fn(&mut Cpu, &[u32]) -> Option<u32>;

pub struct Api {
    pub name: &'static str,
    /// The ordinal it is exported under, or 0 for the DLL's own code,
    /// which it doesn't export: Windows 98 SE's ordinal for it, or one
    /// after Windows' last for a function Windows doesn't have
    /// (ordinals.rs).
    pub ordinal: u16,
    /// How many 32-bit arguments it takes.
    pub args: u8,
    pub conv: Conv,
    pub handler: Handler,
}

pub struct Dll {
    /// Its file name, as programs import it.
    pub name: &'static str,
    /// Where it is loaded. The system DLLs sit where Windows 95 has
    /// them, the others in free slots below them. No two images may
    /// overlap, the forwarders' (forwarders.rs) included: the tests
    /// `dll_images_dont_overlap` and
    /// `forwarders_dont_overlap_the_built_in_dlls` check that.
    pub base: u32,
    pub apis: &'static [Api],
    /// Its variables, in a writable data section after the code: the C
    /// runtime's `_iob` and `_environ`, which programs import as data.
    pub vars: &'static [Var],
    /// What fills the variables of a process the DLL is loaded in, once
    /// the process has its memory, heap and environment.
    pub init: Option<Init>,
    /// What gives back what `init` took, at the last FreeLibrary.
    pub term: Option<Term>,
    /// The tables of methods of its COM interfaces (com.rs), after the
    /// stubs in its code section.
    pub vtables: &'static [Vtable],
    /// Its resources, which programs find with FindResourceA on its
    /// handle.
    pub resources: Option<Resources>,
}

/// A COM interface's table of methods, which the DLL's objects of it
/// point to: each method a function of the DLL, by its name in `apis`.
/// Methods are stdcall, and take the object as their first argument.
pub struct Vtable {
    pub name: &'static str,
    pub methods: &'static [&'static str],
}

/// A variable of a built-in DLL: `size` bytes of its data section, zeroed
/// until `Dll::init` fills them. Exported by `name` unless its ordinal is
/// 0, as the DLL's own state is.
pub struct Var {
    pub name: &'static str,
    pub ordinal: u16,
    pub size: u32,
}

/// A DLL's `init`: the process, which isn't the running one yet.
pub type Init = fn(&mut crate::bus::Bus, &mut super::Process) -> Option<()>;

/// A DLL's `term`: the process it is going from.
pub type Term = fn(&mut crate::bus::Bus, &mut super::Process);

/// A DLL's `resources`: each one's type, name, language and data.
pub type Resources = fn() -> Vec<(ResourceType, u16, u16, Vec<u8>)>;

/// A resource type: Windows' own have numbers, others may have names.
pub enum ResourceType {
    Number(u16),
    Named(&'static str),
}

/// The built-in DLLs. Append only (see the module's notes).
pub static DLLS: &[&Dll] = &[
    &super::kernel32::DLL,
    &super::advapi32::DLL,
    &super::msvcrt::DLL,
    &super::user32::DLL,
    &super::gdi32::DLL,
    &super::ole32::DLL,
    &super::ddraw::DLL,
    &super::dsound::DLL,
    &super::dinput::DLL,
    &super::winmm::DLL,
    &super::glide::DLL,
    &super::dplayx::DLL,
    &super::shell32::DLL,
    &super::comctl32::DLL,
    &super::comdlg32::DLL,
    &super::wsock32::DLL,
    &super::ntdll::DLL,
    &super::dmusic::DMUSIC,
    &super::dmusic::DMIME,
    &super::dmusic::DMLOADER,
    &super::dmusic::DMSTYLE,
    &super::dmusic::DMBAND,
    &super::dmusic::DMCOMPOS,
    &super::lz32::DLL,
    &super::verdll::DLL,
    &super::oleaut32::DLL,
    &super::advpack::DLL,
    &super::winspool::DLL,
    &super::mpr::DLL,
    &super::d3d8::DLL,
    &super::imagehlp::DLL,
    &super::ws2_32::DLL,
    &super::msimg32::DLL,
    &super::opengl32::DLL,
    &super::wow32::DLL,
    &super::vfw::msvfw32::DLL,
    &super::vfw::avifil32::DLL,
    &super::dinput::DLL8,
    &super::msacm32::DLL,
    &super::dciman32::DLL,
    &super::wnaspi32::DLL,
    &super::dshow::QUARTZ,
    &super::dshow::AMSTREAM,
    &super::glide::DLL3,
    &super::dplayx::DPLAY,
    &super::tapi32::DLL,
    &super::imm32::DLL,
    &super::glu32::DLL,
    &super::oledlg::DLL,
    &super::olepro32::DLL,
    &super::wing32::DLL,
    &super::dpnet::DLL,
    &super::rpcrt4::DLL,
    &super::d3drm::DLL,
    &super::riched32::DLL,
    &super::olesvr32::DLL,
    &super::netapi32::DLL,
    &super::shlwapi::DLL,
    &super::d3d9::DLL,
    &super::riched32::DLL20,
    &super::dxdiagn::DLL,
    &super::wininet::DLL,
    &super::shfolder::DLL,
    &super::d3dxof::DLL,
    &super::msxml::DLL,
    &super::shdocvw::DLL,
    &super::setupapi::DLL,
    &super::wintrust::DLL,
    &super::iphlpapi::DLL,
    &super::mfc42::DLL,
    &super::streamci::DLL,
    &super::rasapi32::DLL,
    &super::urlmon::DLL,
    &super::ctl3d32::DLL,
];

/// Bytes each function's stub takes.
pub const STUB: u32 = 8;
/// Where the stubs start in a built-in DLL: its first section.
const CODE_RVA: u32 = 0x1000;

/// The measures of the image of Windows' own DLL that the built-in one
/// has too, from fixtures/probe-dll-image-layout.
struct Shape {
    /// Where its section `.text` ends.
    text_end: u32,
    /// Its header's SizeOfCode, SizeOfInitializedData, BaseOfData and
    /// SizeOfImage.
    code: u32,
    data: u32,
    data_base: u32,
    image: u32,
}

/// Where the exports of a DLL with a `Shape` start: where Windows 98 SE's
/// KERNEL32 has its section `.text`, and a page into Windows 95's.
const TEXT_RVA: u32 = 0x9000;
/// Where the functions given as code start in a DLL with a `Shape`:
/// after the most exported stubs it can have, so that a function added
/// later moves none of them.
const TEXT_CODE_RVA: u32 = TEXT_RVA + MAX_APIS as u32 * STUB;

/// The shape of the DLL's image, if it has Windows' own. Its exports then
/// point into `.text`: at a second stub of each function, or at its code.
/// The stubs in the first section, which Rust and older saved states
/// know the addresses of, stay where every built-in DLL has them.
fn shape(dll: &Dll, version: super::version::WindowsVersion) -> Option<Shape> {
    use super::version::WindowsVersion;
    if !has_shape(dll) {
        return None;
    }
    Some(match version {
        WindowsVersion::Win95 => Shape {
            text_end: 0x4_9548,
            code: 0x4_A200,
            data: 0x1_AC00,
            data_base: 0x4_C000,
            image: 0x6_8000,
        },
        // Windows 98's first edition hasn't been measured.
        WindowsVersion::Win98 | WindowsVersion::Win98Se => Shape {
            text_end: 0x5_5905,
            code: 0x5_6000,
            data: 0x1_8A00,
            data_base: 0x5_9000,
            image: 0x7_3000,
        },
    })
}

/// Whether `dll` has a `Shape`. It can have no vtables or variables.
pub(super) fn has_shape(dll: &Dll) -> bool {
    dll.name == "KERNEL32.DLL"
}

/// The address of the second stub of a function of `dll`, which its
/// export points at, by the address `first` of the one in the first
/// section (`stub_address`): for a DLL whose functions have two each
/// (`shape`).
pub(super) fn exported_stub(dll: &Dll, first: u32) -> Option<u32> {
    has_shape(dll).then(|| first + (TEXT_RVA - CODE_RVA))
}

/// The built-in DLL a program's import of `name` names: "KERNEL32.DLL",
/// "kernel32.dll" and "KERNEL32" all do, and a driver's full name,
/// "WINSPOOL.DRV".
pub fn find_dll(name: &str) -> Option<usize> {
    let name = name.trim();
    let split = name.len().saturating_sub(4);
    let base = match name.get(split..) {
        Some(ext) if ext.eq_ignore_ascii_case(".dll") => &name[..split],
        _ => name,
    };
    DLLS.iter().position(|dll| {
        dll.name[..dll.name.len() - 4].eq_ignore_ascii_case(base)
            || dll.name.eq_ignore_ascii_case(name)
    })
}

/// The trap id of function `api` of the DLL `dll` (its place in
/// `DLLS`). A DLL or a table past what the ids have room for stops the
/// emulator, as one would take another function's id.
pub const fn id(dll: usize, api: usize) -> u32 {
    assert!(dll < MAX_DLLS, "no trap id for a DLL past the 256th");
    assert!(api < MAX_APIS, "no trap id for a function past a DLL's 4096th");
    (dll << API_BITS | api) as u32
}

/// The DLL and the function, by their places, that the id `id` of a
/// built-in DLL's function names (`id`), whether or not they are there.
pub fn split(id: u32) -> (usize, usize) {
    ((id >> API_BITS) as usize, id as usize & (MAX_APIS - 1))
}

/// Whether the function of the id `id`, of a built-in DLL (16-bit modules
/// have ids of their own), only reads the emulated clock in milliseconds:
/// GetTickCount, timeGetTime, or the system's time (GetSystemTime,
/// GetLocalTime, GetSystemTimeAsFileTime), which programs call in a loop
/// to wait (`idle::clock_read`).
pub fn reads_clock(id: u32) -> bool {
    static IDS: std::sync::OnceLock<[Option<u32>; 5]> = std::sync::OnceLock::new();
    let find = |dll: &str, name: &str| {
        let dll = find_dll(dll)?;
        let api = DLLS[dll].apis.iter().position(|api| api.name == name)?;
        Some(self::id(dll, api))
    };
    IDS.get_or_init(|| {
        [
            find("KERNEL32", "GetTickCount"),
            find("WINMM", "timeGetTime"),
            find("KERNEL32", "GetSystemTimeAsFileTime"),
            find("KERNEL32", "GetSystemTime"),
            find("KERNEL32", "GetLocalTime"),
        ]
    })
    .contains(&Some(id))
}

/// Whether the function of the id `id` is one of
/// `screen::api_settles`: a bit for every id, worked out once.
fn settles(id: u32) -> bool {
    static BITS: std::sync::OnceLock<Vec<u64>> = std::sync::OnceLock::new();
    has_bit(BITS.get_or_init(|| bits(super::screen::api_settles)), id)
}

/// Whether the function of the id `id` takes the system's lock
/// (`ddraw::system_lock::takes`): a bit for every id, worked out once.
fn takes_system_lock(id: u32) -> bool {
    static BITS: std::sync::OnceLock<Vec<u64>> = std::sync::OnceLock::new();
    has_bit(BITS.get_or_init(|| bits(super::ddraw::system_lock::takes)), id)
}

/// Whether `call` may do something before the function of the id `id`
/// besides reading its arguments: draw what a ToadForce has queued, or
/// wait for the system's lock.
#[cfg(test)]
pub(crate) fn comes_first(id: u32) -> bool {
    settles(id) || takes_system_lock(id)
}

/// A bit for the id of every built-in DLL's function, on where `pick`
/// holds for the DLL's name and the function's.
fn bits(pick: impl Fn(&str, &str) -> bool) -> Vec<u64> {
    let mut bits = vec![0u64; (DLLS.len() << API_BITS) / 64];
    for (d, dll) in DLLS.iter().enumerate() {
        for (a, api) in dll.apis.iter().enumerate() {
            if pick(dll.name, api.name) {
                let id = self::id(d, a) as usize;
                bits[id >> 6] |= 1 << (id & 63);
            }
        }
    }
    bits
}

/// Whether the bit of the id `id` is on in `bits`.
fn has_bit(bits: &[u64], id: u32) -> bool {
    bits.get(id as usize >> 6)
        .is_some_and(|word| word >> (id & 63) & 1 != 0)
}

/// What a ToadForce's driver queued is drawn before the function `id`
/// runs, if it may read video memory or let the program read it. A
/// display list does the same before each call it replays.
pub fn settle_before(cpu: &mut Cpu, id: u32) {
    if cpu.bus.toadforce_queued() && settles(id) {
        super::screen::settle(cpu);
    }
}

/// The DLL and function of the id `id`.
pub fn api(id: u32) -> Option<(&'static Dll, &'static Api)> {
    if id >= super::FIRST_MISSING {
        return None;
    }
    let (dll, api) = split(id);
    let dll = DLLS.get(dll)?;
    Some((dll, dll.apis.get(api)?))
}

/// "KERNEL32.WriteFile", for the trace and debuggers.
pub fn function_name(id: u32) -> Option<String> {
    let (dll, api) = api(id)?;
    Some(format!("{}.{}", &dll.name[..dll.name.len() - 4], api.name))
}

/// The address of the stub of function `api` of the DLL `dll`.
pub fn stub_address(dll: usize, api: usize) -> u32 {
    let dll = DLLS[dll];
    dll.base + CODE_RVA + stub_offset(dll, api)
}

/// Cumulative counts of stubs and vtables at each point where
/// new stubs went after the vtables in preceding images.
fn legacy_layouts(dll: &Dll) -> &'static [(usize, usize)] {
    match dll.name {
        // Roots, frames and devices, then viewports, lights and arrays in
        // the second RX page, and mesh builders, user visuals, faces and
        // arrays of faces in the third.
        "D3DRM.DLL" => &[
            (56, 1),
            (64, 3),
            (168, 8),
            (215, 14),
            (257, 18),
            (287, 21),
            (292, 24),
            (361, 32),
            (385, 39),
            (459, 44),
            (501, 51),
        ],
        "DSOUND.DLL" => &[(77, 7)],
        // Through CoFileTimeNow, before the menu descriptor exports, and
        // through IOleAdviseHolder's methods, before CreateBindCtx.
        "OLE32.DLL" => &[(177, 9), (191, 10)],
        // Through VarI1FromI2, before OleCreatePropertyFrame: the fonts,
        // pictures and type libraries of states saved before it point at
        // the vtables there. Then through OleCreatePropertyFrame, before
        // VarDateFromStr, which moves no vtable: the entry gives a state
        // saved between the two the new stub.
        "OLEAUT32.DLL" => &[(307, 16), (308, 16)],
        // Through Instrument_SetPatch, before IKsControl's methods.
        "DMUSIC.DLL" => &[(63, 9)],
        // Through DisplayDialogProc, before the Internet shortcut's
        // IUniformResourceLocator methods.
        "SHELL32.DLL" => &[(106, 4)],
        // Through CreateEditableStream, before AVIFileOpenW.
        "AVIFIL32.DLL" => &[(77, 3)],
        // Through Server_RegisterLobby, before the NAT helpers' object's
        // methods and functions: the peer's, lobbied application's,
        // address's, client's and server's vtables stay where states saved
        // before them have their objects point.
        "DPNET.DLL" => &[(120, 5)],
        // Through DIDW_GetDeviceInfo and through
        // IDirectPlayLobbyX_WaitForConnectionSettings, before their
        // DllRegisterServer and DllUnregisterServer: the objects of
        // states saved before them point at the vtables there.
        "DINPUT.DLL" => &[(48, 4)],
        "DPLAYX.DLL" => &[(97, 13)],
        // Through UuidFromStringA, before UuidEqual: the class objects of
        // proxy/stub DLLs in states saved before it point at
        // IPSFactoryBuffer's vtable there.
        "RPCRT4.DLL" => &[(49, 1)],
        // The window procedure alone, before IRichEditOle.
        "RICHED32.DLL" | "RICHED20.DLL" => &[(1, 0)],
        // Through IEnumRegFilters' methods, before IEnumFilters' and
        // IOverlay's: the filter graphs of states saved before them point
        // at the vtables there.
        "QUARTZ.DLL" => &[(283, 24)],
        // Through IAudioData, before the Layer-3 transform, and through
        // that transform, before the splitter of IGraphBuilder::Render.
        "AMSTREAM.DLL" => &[(51, 6), (88, 12)],
        _ => &[],
    }
}

fn methods_size(vtables: &[Vtable]) -> u32 {
    4 * vtables.iter().map(|v| v.methods.len() as u32).sum::<u32>()
}

// D3DRM's original code, variables and exports already have guest
// pointers into them. Start the next group after all three pages. The
// group for which that page has no room starts the page behind it.
pub(super) const RM_TEXT2: u32 = 0x4000;
pub(super) const RM_TEXT3: u32 = 0x5000;
const RM_FIRST_SIZE: u32 = 3788;
const RM_SECOND_SIZE: u32 = 2904;

fn group_end(dll: &Dll, apis: usize, first: usize, tables: usize, padding: u32) -> u32 {
    let end = padding + methods_size(&dll.vtables[first..tables]);
    let stubs = apis as u32 * STUB;
    match (dll.name, apis) {
        ("D3DRM.DLL", 215) => {
            debug_assert_eq!(stubs + end, RM_FIRST_SIZE);
            RM_TEXT2 - CODE_RVA - stubs
        }
        ("D3DRM.DLL", 385) => {
            debug_assert_eq!(CODE_RVA + stubs + end, RM_TEXT2 + RM_SECOND_SIZE);
            RM_TEXT3 - CODE_RVA - stubs
        }
        _ => end.next_multiple_of(STUB),
    }
}

fn stub_offset(dll: &Dll, api: usize) -> u32 {
    let mut offset = 0;
    let mut first = 0;
    for &(apis, tables) in legacy_layouts(dll) {
        if api < apis {
            break;
        }
        offset = group_end(dll, apis, first, tables, offset);
        first = tables;
    }
    api as u32 * STUB + offset
}

/// Variables start at multiples of this in the data section.
const VAR_ALIGN: u32 = 8;

/// Bytes the stubs of the DLL `dll` take, and the vtables after them:
/// where the functions given as code start in the code section.
fn stubs_size(dll: &Dll) -> u32 {
    vtable_offset(dll, dll.vtables.len())
}

/// The code of each function of `dll` given as code (`Conv::Code`): its
/// place in `apis`, its offset in the code section, and the code.
fn functions_as_code(dll: &Dll) -> impl Iterator<Item = (usize, u32, &'static [u8])> + '_ {
    let mut at = if has_shape(dll) {
        TEXT_CODE_RVA - CODE_RVA
    } else {
        stubs_size(dll)
    };
    dll.apis.iter().enumerate().filter_map(move |(i, api)| {
        let (code, _) = api.conv.code()?;
        let offset = at;
        at += code.len() as u32;
        Some((i, offset, code))
    })
}

/// Bytes the code section of the DLL `dll` takes: the stubs, the vtables
/// and the functions given as code.
fn code_size(dll: &Dll) -> u32 {
    let code: u32 = functions_as_code(dll)
        .map(|(_, _, code)| code.len() as u32)
        .sum();
    stubs_size(dll) + code
}

/// Where the data section of the DLL `dll` starts: the page after its
/// code.
fn data_rva(dll: &Dll) -> u32 {
    let size = if dll.name == "D3DRM.DLL" {
        RM_FIRST_SIZE
    } else {
        code_size(dll)
    };
    CODE_RVA + size.next_multiple_of(0x1000)
}

/// The address of the vtable `vtable` of the DLL `dll`.
pub fn vtable_address(dll: usize, vtable: usize) -> u32 {
    vtables()[dll].addresses[vtable]
}

/// The place in the DLL `dll`'s list of the vtable at `address`, if one
/// of its vtables is there. A COM call looks its interface up by this
/// (`com::interface_of`), thousands of times a frame in No One Lives
/// Forever, so the addresses are worked out once.
pub fn vtable_at(dll: usize, address: u32) -> Option<usize> {
    let tables = &vtables()[dll];
    let offset = address.wrapping_sub(tables.first);
    let place = *tables.places.get(offset as usize / 4)?;
    (offset.is_multiple_of(4) && place != NO_VTABLE).then_some(place as usize)
}

/// What `VtableAddresses::places` has where no vtable starts.
const NO_VTABLE: u16 = u16::MAX;

/// The vtables' addresses of one built-in DLL.
struct VtableAddresses {
    /// By their place in the DLL's list.
    addresses: Vec<u32>,
    /// The lowest of the addresses.
    first: u32,
    /// The place of the vtable at each DWORD from there on, or
    /// `NO_VTABLE`.
    places: Vec<u16>,
}

impl VtableAddresses {
    fn new(addresses: Vec<u32>) -> VtableAddresses {
        let first = addresses.iter().copied().min().unwrap_or(0);
        let last = addresses.iter().copied().max().unwrap_or(0);
        let mut places = vec![NO_VTABLE; ((last - first) / 4) as usize + 1];
        // From the last: one with no methods shares its address with the
        // next, and the first of the two is the one there.
        for (place, &address) in addresses.iter().enumerate().rev() {
            places[((address - first) / 4) as usize] = place as u16;
        }
        VtableAddresses {
            addresses,
            first,
            places,
        }
    }
}

/// The vtables' addresses of every built-in DLL, in `DLLS`' order,
/// worked out on first use: they follow from the static tables alone.
fn vtables() -> &'static [VtableAddresses] {
    static TABLE: std::sync::OnceLock<Vec<VtableAddresses>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        DLLS.iter()
            .map(|d| {
                let offsets = (0..d.vtables.len()).map(|v| vtable_offset(d, v));
                VtableAddresses::new(offsets.map(|at| d.base + CODE_RVA + at).collect())
            })
            .collect()
    })
}

fn vtable_offset(dll: &Dll, vtable: usize) -> u32 {
    let mut first = 0;
    let mut padding = 0;
    for &(apis, tables) in legacy_layouts(dll) {
        if vtable < tables {
            return apis as u32 * STUB + padding + methods_size(&dll.vtables[first..vtable]);
        }
        padding = group_end(dll, apis, first, tables, padding);
        first = tables;
    }
    dll.apis.len() as u32 * STUB + padding + methods_size(&dll.vtables[first..vtable])
}

/// The offset of each variable of `dll` in its data section, and the
/// section's size.
fn var_offsets(dll: &Dll) -> (Vec<u32>, u32) {
    let mut at = 0;
    let offsets = dll
        .vars
        .iter()
        .map(|var| {
            let offset = at;
            at = (at + var.size).next_multiple_of(VAR_ALIGN);
            offset
        })
        .collect();
    (offsets, at)
}

/// The address of the variable `var` of the DLL `dll`. MSVCRT asks for
/// its heap's handle on every malloc and free, so the addresses are
/// worked out once, as the vtables' are.
pub fn var_address(dll: usize, var: usize) -> u32 {
    static TABLE: std::sync::OnceLock<Vec<Vec<u32>>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        DLLS.iter()
            .map(|d| {
                let data = d.base + data_rva(d);
                var_offsets(d).0.into_iter().map(|o| data + o).collect()
            })
            .collect()
    })[dll][var]
}

/// Fill the variables of the built-in DLLs `process` has loaded, for it
/// (`Dll::init`). None when it runs out of memory.
pub fn init_process(bus: &mut crate::bus::Bus, process: &mut super::Process) -> Option<()> {
    for dll in DLLS {
        let loaded = process.modules.iter().any(|m| m.base == dll.base);
        if let Some(init) = dll.init.filter(|_| loaded) {
            init(bus, process)?;
        }
    }
    Some(())
}

/// The stub of the function with id `id`, which takes `args` arguments
/// the way `conv` says. For a function given as code (`Conv::Code`) this
/// is the trap and `RET` it had before, which `builder` doesn't write: its
/// stub there is a jump to its code (`jump`).
pub fn stub(id: u32, args: u8, conv: Conv) -> [u8; STUB as usize] {
    const TRAP: usize = TRAP_LEN as usize;
    // The trap and a RET that takes the arguments off fit.
    const _: () = assert!(TRAP + 3 <= STUB as usize);
    let mut code = [0x90; STUB as usize];
    code[..TRAP].copy_from_slice(&super::trap(id));
    if conv == Conv::Loop {
        // JMP back to the trap.
        code[TRAP..TRAP + 2].copy_from_slice(&[0xEB, (-(TRAP as i8) - 2) as u8]);
    } else if conv == Conv::Stdcall && args > 0 {
        let [lo, hi] = (args as u16 * 4).to_le_bytes();
        code[TRAP..TRAP + 3].copy_from_slice(&[0xC2, lo, hi]);
    } else {
        code[TRAP] = 0xC3;
    }
    code
}

/// The stub of a function given as code: a JMP from the stub at RVA
/// `from` to its code at RVA `to`.
fn jump(from: u32, to: u32) -> [u8; STUB as usize] {
    let mut code = [0x90; STUB as usize];
    code[0] = 0xE9;
    code[1..5].copy_from_slice(&to.wrapping_sub(from + 5).to_le_bytes());
    code
}

/// The time stamp in the header of the built-in DLL `name`. The loader
/// copies a DLL's time stamp into the import descriptors it binds
/// (`loader.rs`), and some programs read a descriptor with 0 there as not
/// bound. KERNEL32 and USER32 get Windows 98 SE's own
/// (fixtures/probe-suspended-process-win98); the DLLs no probe has read,
/// and the forwarder files of the system directory (forwarders.rs), get
/// KERNEL32's, which isn't 0 either.
pub(crate) fn time_stamp(name: &str) -> u32 {
    const KERNEL32: u32 = 0x371F_C2B3;
    const USER32: u32 = 0x3720_A1CD;
    match name {
        "USER32.DLL" => USER32,
        _ => KERNEL32,
    }
}

/// The image of the built-in DLL `dll`: its stubs and export directory,
/// with the functions `version` of Windows has (version.rs).
pub fn image(index: usize, version: super::version::WindowsVersion) -> pe::Image {
    pe::Image::load(&builder(index, version).build()).expect("a built-in DLL's image")
}

/// The file of the built-in DLL `dll` in the system directory
/// (dll_files.rs): its image, and the version resource GetFileVersionInfo
/// gives for it (verdll.rs).
pub fn file(index: usize, version: super::version::WindowsVersion) -> Vec<u8> {
    let mut b = builder(index, version);
    let resource = super::verdll::builtin_version(DLLS[index].name, version);
    b.resource(RT_VERSION, VS_VERSION_INFO, LANG_ENGLISH_US, &resource);
    b.build()
}

/// RT_VERSION, the version resource's name, and the language it is in.
const RT_VERSION: u16 = 16;
const VS_VERSION_INFO: u16 = 1;
const LANG_ENGLISH_US: u16 = 0x0409;

/// The code added after the original stubs and vtables, for restoring a
/// saved image without moving the code or COM pointers it already has.
pub(super) fn appended_code(index: usize) -> Option<(u32, Vec<u8>)> {
    let &(apis, _) = legacy_layouts(DLLS[index]).first()?;
    let at = stub_address(index, apis);
    Some((at, appended_at(index, at)?))
}

/// Only append at a known boundary. Each earlier table must stay
/// at its original address, including its trailing alignment.
pub(super) fn appended_at(index: usize, free: u32) -> Option<Vec<u8>> {
    let dll = DLLS[index];
    let offset = free.checked_sub(dll.base + CODE_RVA)?;
    if !legacy_layouts(dll)
        .iter()
        .any(|&(apis, _)| stub_offset(dll, apis) == offset)
    {
        return None;
    }
    let (mut code, _) = code_and_entries(index);
    // A suffix in the first page must stop before the data section, and
    // one in the second before the third. Older viewport images already
    // have the separate RX page.
    if dll.name == "D3DRM.DLL" {
        if offset < RM_TEXT2 - CODE_RVA {
            code.truncate(RM_FIRST_SIZE as usize);
        } else if offset < RM_TEXT3 - CODE_RVA {
            code.truncate((RM_TEXT2 - CODE_RVA + RM_SECOND_SIZE) as usize);
        }
    }
    (offset as usize <= code.len()).then(|| code.split_off(offset as usize))
}

fn code_and_entries(index: usize) -> (Vec<u8>, Vec<u32>) {
    let dll = DLLS[index];
    // Where each function's export points: its stub, or its code.
    let mut entries: Vec<u32> = (0..dll.apis.len())
        .map(|i| CODE_RVA + stub_offset(dll, i))
        .collect();
    for (i, offset, _) in functions_as_code(dll) {
        entries[i] = CODE_RVA + offset;
    }
    let mut code = vec![0; stubs_size(dll) as usize];
    for (i, api) in dll.apis.iter().enumerate() {
        let offset = stub_offset(dll, i);
        let bytes = match api.conv {
            Conv::Code(_) | Conv::CodeVars(..) => jump(CODE_RVA + offset, entries[i]),
            conv => stub(id(index, i), api.args, conv),
        };
        let at = offset as usize;
        code[at..at + bytes.len()].copy_from_slice(&bytes);
    }
    if has_shape(dll) {
        // The exported functions' second stubs, then the code.
        code.resize((TEXT_CODE_RVA - CODE_RVA) as usize, 0);
        for (i, api) in dll.apis.iter().enumerate() {
            if api.ordinal != 0 && api.conv.is_trap() {
                entries[i] = TEXT_RVA + i as u32 * STUB;
                let at = (entries[i] - CODE_RVA) as usize;
                let bytes = stub(id(index, i), api.args, api.conv);
                code[at..at + bytes.len()].copy_from_slice(&bytes);
            }
        }
    }
    for (i, vtable) in dll.vtables.iter().enumerate() {
        let start = vtable_offset(dll, i) as usize;
        for (n, &name) in vtable.methods.iter().enumerate() {
            let method = dll
                .apis
                .iter()
                .position(|api| api.name == name)
                .unwrap_or_else(|| panic!("{} has no {} for {}", dll.name, name, vtable.name));
            let addr = stub_address(index, method).to_le_bytes();
            let at = start + n * addr.len();
            code[at..at + addr.len()].copy_from_slice(&addr);
        }
    }
    for (i, offset, function) in functions_as_code(dll) {
        debug_assert_eq!(code.len() as u32, offset);
        code.extend_from_slice(function);
        let fixups = dll.apis[i].conv.code().map_or(&[][..], |(_, f)| f);
        for fixup in fixups {
            let at = (offset as usize + fixup.at)..(offset as usize + fixup.at + 4);
            let plus = u32::from_le_bytes(code[at.clone()].try_into().unwrap());
            let address = var_address(index, fixup.var).wrapping_add(plus);
            code[at].copy_from_slice(&address.to_le_bytes());
        }
    }
    (code, entries)
}

/// The image of the built-in DLL, ready to build.
fn builder(index: usize, version: super::version::WindowsVersion) -> pe::Builder {
    let dll = DLLS[index];
    let mut b = pe::Builder::dll(dll.base, dll.name);
    b.time_stamp(time_stamp(dll.name));
    let (code, entries) = code_and_entries(index);
    let executable = pe::SCN_CODE | pe::SCN_EXECUTE | pe::SCN_READ;
    let first = if dll.name == "D3DRM.DLL" {
        &code[..RM_FIRST_SIZE as usize]
    } else if has_shape(dll) {
        &code[..stubs_size(dll) as usize]
    } else {
        &code
    };
    let shape = shape(dll, version);
    // Windows' KERNEL32 calls its first section, of code too, this.
    let name = if shape.is_some() { "_FREQASM" } else { ".text" };
    let rva = b.section(name, first, executable);
    debug_assert_eq!(rva, CODE_RVA);
    if let Some(shape) = shape {
        let text = &code[(TEXT_RVA - CODE_RVA) as usize..];
        let size = shape.text_end - TEXT_RVA;
        debug_assert!(text.len() <= size as usize);
        b.skip_to(TEXT_RVA);
        b.section_sized(".text", text, size, executable);
        b.size_of_code(shape.code)
            .data(shape.data, shape.data_base)
            .size_of_image(shape.image);
    }
    for (i, api) in dll.apis.iter().enumerate() {
        if api.ordinal != 0 && super::version::exports(version, dll.name, api.name) {
            // MFC42's internal dispatch labels are not PE exports.
            let name = (dll.name != "MFC42.DLL").then_some(api.name);
            b.export(name, api.ordinal, entries[i]);
        }
    }
    if !dll.vars.is_empty() {
        let (offsets, size) = var_offsets(dll);
        let data = b.section_sized(
            ".data",
            &[],
            size,
            pe::SCN_INITIALIZED_DATA | pe::SCN_READ | pe::SCN_WRITE,
        );
        debug_assert_eq!(data, data_rva(dll));
        for (var, offset) in dll.vars.iter().zip(offsets) {
            if var.ordinal != 0 {
                let name = (dll.name != "MFC42.DLL").then_some(var.name);
                b.export(name, var.ordinal, data + offset);
            }
        }
    }
    if dll.name == "D3DRM.DLL" {
        b.finish_exports();
        let second = (RM_TEXT2 - CODE_RVA) as usize;
        let second = &code[second..second + RM_SECOND_SIZE as usize];
        let third = &code[(RM_TEXT3 - CODE_RVA) as usize..];
        for (name, code, rva) in [(".text2", second, RM_TEXT2), (".text3", third, RM_TEXT3)] {
            assert!(code.len() <= 0x1000);
            let at = b.section(name, code, executable);
            assert_eq!(at, rva);
        }
    }
    for (kind, name, language, data) in dll.resources.map(|r| r()).unwrap_or_default() {
        match kind {
            ResourceType::Number(kind) => b.resource(kind, name, language, &data),
            ResourceType::Named(kind) => b.named_resource(kind, name, language, &data),
        };
    }
    b
}

/// How many words of the stack `call` reads at once: the return address and
/// the arguments of nearly every function.
const STACK_WORDS: usize = 8;

/// Run the function the trap with id `id` is the stub of, on the
/// program's stack: its return address, then its arguments.
pub fn call(cpu: &mut Cpu, id: u32) {
    let Some((dll, api)) = api(id) else {
        // Win32 code runs in flat segments, so EIP is the linear address
        // the process's modules are found by.
        let eip = cpu.eip();
        let module = super::running(cpu).and_then(|p| {
            p.modules
                .iter()
                .find(|m| (m.base..m.base.saturating_add(m.size)).contains(&eip))
                .map(|m| m.name.clone())
        });
        super::fatal(cpu, &unknown_message(id, module.as_deref()), None);
        return;
    };
    if super::ddraw::system_lock::held(cpu) && takes_system_lock(id) {
        if super::ddraw::system_lock::held_by_another(cpu) {
            super::ddraw::system_lock::wait(cpu);
            return;
        }
        let tid = super::user32::current_tid(cpu);
        super::ddraw::system_lock::turn_ended(&mut cpu.bus.win32, tid);
    }
    cpu.set_eip(cpu.eip().wrapping_add(TRAP_LEN));
    let esp = cpu.esp();
    // A game fix waiting for code a copy protection decrypts
    // (`game_fixes::Kind::Win32ProgramAfterDecrypt`): every other process
    // pays this one test of a None.
    if super::running(cpu).is_some_and(|p| p.decrypted_fix.is_some()) {
        super::decrypted_fix_call(cpu, esp);
    }
    let profile = crate::profile::zone(crate::profile::Zone::Win32Args);
    // The arguments, in an array on the stack unless there are more than
    // 16: this runs for every call the program makes.
    let mut few = [0u32; 16];
    let mut many = Vec::new();
    let args: &mut [u32] = match few.get_mut(..api.args as usize) {
        Some(args) => args,
        None => {
            many.resize(api.args as usize, 0);
            &mut many
        }
    };
    // Where it was called from, for the log. With arguments on the
    // return address's page, it is read with them, as that page is there
    // if they are.
    let traced = super::trace::on(cpu);
    let with_caller =
        traced && !args.is_empty() && (esp & 0xFFF) + 4 * (args.len() as u32 + 1) <= 0x1000;
    let first = if with_caller { 0 } else { 4 };
    // Read in one piece: the page tables are walked once for each
    // page the arguments are on, which is one for nearly every call.
    let mut raw = [0u8; 68];
    let mut more = Vec::new();
    let len = 4 * (args.len() + 1) - first;
    let raw: &mut [u8] = match raw.get_mut(..len) {
        Some(raw) => raw,
        None => {
            more.resize(len, 0);
            &mut more
        }
    };
    // The program pushed the arguments a moment ago, so the TLB nearly
    // always has their page. The copy has a fixed length, as a call of the
    // C library's copy for a few words costs more than the words.
    match cpu.program_bytes::<{ 4 * STACK_WORDS }>(esp) {
        Some(stack) if first + len <= stack.len() => {
            let stack = stack.as_chunks::<4>().0;
            let words = raw.as_chunks_mut::<4>().0;
            for (word, &at) in words.iter_mut().zip(&stack[first / 4..]) {
                *word = at;
            }
        }
        _ => cpu.bus.guest_read_bytes(esp.wrapping_add(first as u32), raw),
    }
    crate::idle::arguments_at(cpu, esp, api.args as u32);
    let (caller, raw) = match with_caller {
        true => raw.split_at(4),
        false => (&[][..], &*raw),
    };
    for (arg, word) in args.iter_mut().zip(raw.as_chunks::<4>().0) {
        *arg = u32::from_le_bytes(*word);
    }
    drop(profile);
    let args = &*args;
    if cpu.bus.guest_faulted() {
        return;
    }
    // Otherwise it is read without a page fault, as a function the entry
    // point returns to has no caller there.
    let caller = match caller.try_into() {
        Ok(word) => Some(u32::from_le_bytes(word)),
        Err(_) if traced => {
            cpu.bus.win32.call_counts.caller_reads += 1;
            super::peek_32(cpu, esp)
        }
        Err(_) => None,
    };
    let caller = caller.unwrap_or(0);
    if traced {
        cpu.bus.win32.call_counts.traced += 1;
    }
    settle_before(cpu, id);
    // A Win32 call names files as Windows 9x's VFAT does, by long names
    // on disk images too (`DiskController::long_name_call`).
    let long_call = cpu.bus.disk.set_long_name_call(true);
    let result = if std::ptr::eq(dll, &super::opengl32::DLL) {
        // OpenGL's calls go by its display lists, which record them
        // while one is being compiled.
        let _profile = crate::profile::zone(crate::profile::Zone::OpenGlCall);
        super::opengl32::call(cpu, split(id).1, api, args)
    } else {
        (api.handler)(cpu, args)
    };
    cpu.bus.disk.set_long_name_call(long_call);
    let _profile = crate::profile::zone(crate::profile::Zone::Win32After);
    // File mappings no handle or view holds go, then the files whose
    // last handle the function closed close in DOS.
    if super::kernel32::programs_have_mappings(cpu) {
        cpu.bus.win32.call_counts.with_mappings += 1;
        if super::kernel32::sweep_mappings(cpu) {
            crate::idle::not_pure(cpu);
        }
    }
    super::object::close_files(&mut cpu.bus);
    if cpu.bus.guest_faulted() {
        return;
    }
    if let Some(value) = result {
        cpu.set_eax(value);
        crate::idle::returned(cpu);
    }
    let module = &dll.name[..dll.name.len() - 4];
    if super::trace3d::on(cpu) {
        super::trace3d::call(cpu, module, api.name, args, result);
    }
    let call = super::trace::Call {
        kind: super::trace::Kind::W32,
        caller,
        id,
        module,
        name: api.name,
    };
    // Nearly every call of a busy program is one of a site that has had its
    // lines, which `count` takes.
    if traced && !super::trace::count(cpu, caller, id) && super::trace::admit(cpu, call) {
        let args: Vec<String> = args.iter().map(|a| format!("{:08X}", a)).collect();
        let result = result.map_or("(no return)".to_string(), |r| format!("{:08X}", r));
        cpu.bus.log_string(&format!(
            "[W32] {:08X}: {}.{}({}) = {}",
            caller,
            module,
            api.name,
            args.join(", "),
            result
        ));
    }
}

/// The fatal message for a call of the stub `id` whose code is in the
/// module `module`: the table's entry for the id's DLL index, so that a
/// stale id (saved states keep their stub ids) shows which DLL it was.
fn unknown_message(id: u32, module: Option<&str>) -> String {
    let from = module.unwrap_or("code outside any module");
    let (index, function) = split(id);
    let table = match DLLS.get(index) {
        Some(dll) => format!(
            "DLL index {} is {}, which has {} functions",
            index,
            dll.name,
            dll.apis.len()
        ),
        None => format!("DLL index {} is not in the table", index),
    };
    format!(
        "a call of the unknown function {:06X}h (from {}; {}; no function {})",
        id, from, table, function
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DINPUT's, DPLAYX's, RPCRT4's, OLEAUT32's, QUARTZ's and
    /// AMSTREAM's vtables, and the first two's variables, stay where they
    /// were before more functions came. The tables start after each
    /// DLL's original stubs, the data on the page after its code.
    #[test]
    fn dlls_vtables_stay_after_their_first_stubs() {
        for (name, apis) in [
            ("DINPUT.DLL", 48),
            ("DPLAYX.DLL", 97),
            ("RPCRT4.DLL", 49),
            ("OLEAUT32.DLL", 307),
            ("QUARTZ.DLL", 283),
            ("AMSTREAM.DLL", 51),
        ] {
            let dll = DLLS[find_dll(name).unwrap()];
            assert!(dll.apis.len() > apis, "{name}");
            assert_eq!(vtable_offset(dll, 0), apis as u32 * STUB, "{name}");
            assert_eq!(data_rva(dll), CODE_RVA + 0x1000, "{name}");
        }
    }

    /// AMSTREAM's Layer-3 vtables stay behind that transform's stubs,
    /// where the objects of states of W32 versions 265 to 269 point at
    /// them. The splitter's stubs and vtables come after them, and such a
    /// state's image gets them there.
    #[test]
    fn amstreams_splitter_follows_the_layer3_vtables() {
        let d = find_dll("AMSTREAM.DLL").unwrap();
        let dll = DLLS[d];
        let first = dll
            .apis
            .iter()
            .position(|a| a.name == "Splitter_GetClassID")
            .unwrap();
        assert_eq!(first, 88);
        let before = methods_size(&dll.vtables[..6]).next_multiple_of(STUB);
        let layer3 = methods_size(&dll.vtables[6..12]);
        let at = 88 * STUB + before;
        assert_eq!(vtable_offset(dll, 6), at);
        let end = (at + layer3).next_multiple_of(STUB);
        assert_eq!(stub_address(d, first), dll.base + CODE_RVA + end);
        assert!(appended_at(d, stub_address(d, first)).is_some());
    }

    /// The DLLs' names in the order of `DLLS`. Saved states keep the
    /// stubs' ids (DLL index << 12 | function), so a DLL goes at the end
    /// of this list, never in the middle: a DLL inserted before others
    /// moves their index, and a state saved before the insert then calls
    /// a different DLL's functions (DINPUT8's function 26 was WOW32's,
    /// index 34, once WOW32 came before it).
    /// Add the new DLL's name here at the end.
    const ORDER: &[&str] = &[
        "KERNEL32.DLL",
        "ADVAPI32.DLL",
        "MSVCRT.DLL",
        "USER32.DLL",
        "GDI32.DLL",
        "OLE32.DLL",
        "DDRAW.DLL",
        "DSOUND.DLL",
        "DINPUT.DLL",
        "WINMM.DLL",
        "GLIDE2X.DLL",
        "DPLAYX.DLL",
        "SHELL32.DLL",
        "COMCTL32.DLL",
        "COMDLG32.DLL",
        "WSOCK32.DLL",
        "NTDLL.DLL",
        "DMUSIC.DLL",
        "DMIME.DLL",
        "DMLOADER.DLL",
        "DMSTYLE.DLL",
        "DMBAND.DLL",
        "DMCOMPOS.DLL",
        "LZ32.DLL",
        "VERSION.DLL",
        "OLEAUT32.DLL",
        "ADVPACK.DLL",
        "WINSPOOL.DRV",
        "MPR.DLL",
        "D3D8.DLL",
        "IMAGEHLP.DLL",
        "WS2_32.DLL",
        "MSIMG32.DLL",
        "OPENGL32.DLL",
        "WOW32.DLL",
        "MSVFW32.DLL",
        "AVIFIL32.DLL",
        "DINPUT8.DLL",
        "MSACM32.DLL",
        "DCIMAN32.DLL",
        "WNASPI32.DLL",
        "QUARTZ.DLL",
        "AMSTREAM.DLL",
        "GLIDE3X.DLL",
        "DPLAY.DLL",
        "TAPI32.DLL",
        "IMM32.DLL",
        "GLU32.DLL",
        "OLEDLG.DLL",
        "OLEPRO32.DLL",
        "WING32.DLL",
        "DPNET.DLL",
        "RPCRT4.DLL",
        "D3DRM.DLL",
        "RICHED32.DLL",
        "OLESVR32.DLL",
        "NETAPI32.DLL",
        "SHLWAPI.DLL",
        "D3D9.DLL",
        "RICHED20.DLL",
        "DXDIAGN.DLL",
        "WININET.DLL",
        "SHFOLDER.DLL",
        "D3DXOF.DLL",
        "MSXML.DLL",
        "SHDOCVW.DLL",
        "SETUPAPI.DLL",
        "WINTRUST.DLL",
        "IPHLPAPI.DLL",
        "MFC42.DLL",
        "STREAMCI.DLL",
        "RASAPI32.DLL",
        "URLMON.DLL",
        "CTL3D32.DLL",
    ];

    #[test]
    fn dlls_are_only_appended() {
        let names: Vec<&str> = DLLS.iter().map(|dll| dll.name).collect();
        assert_eq!(names, ORDER, "a DLL inserted before the end moves every later stub id");
    }

    /// Two DLLs whose images overlap can't both be loaded: the second
    /// would be mapped over the first.
    #[test]
    fn dll_images_dont_overlap() {
        let version = super::super::version::WindowsVersion::Win98Se;
        let mut spans: Vec<(u32, u32, &str)> = (0..DLLS.len())
            .map(|i| {
                let size = image(i, version).headers.size_of_image;
                (DLLS[i].base, DLLS[i].base + size, DLLS[i].name)
            })
            .collect();
        spans.sort();
        for pair in spans.windows(2) {
            let ((_, end, a), (start, _, b)) = (pair[0], pair[1]);
            assert!(end <= start, "{a} ends at {end:08X}, past {b}'s base {start:08X}");
        }
    }

    /// MSVCRT's _ftol is code of its own (`Conv::Code`): its export points
    /// at the code, after the stubs, and its stub jumps there.
    #[test]
    fn a_function_given_as_code_is_exported_and_its_stub_jumps_to_it() {
        let msvcrt = find_dll("MSVCRT.DLL").unwrap();
        let dll = DLLS[msvcrt];
        let index = dll.apis.iter().position(|a| a.name == "_ftol").unwrap();
        let Conv::Code(code) = dll.apis[index].conv else {
            panic!("_ftol is a trap");
        };
        let image = image(msvcrt, super::super::version::WindowsVersion::Win98Se);
        let export = image.exports().unwrap().unwrap();
        let pe::ExportTarget::Rva(rva) = export.by_name("_ftol").unwrap().target else {
            panic!("_ftol is forwarded");
        };
        assert!(
            rva >= CODE_RVA + stubs_size(dll),
            "{rva:X} is among the stubs"
        );
        assert_eq!(&image.data[rva as usize..][..code.len()], code);
        let stub = (stub_address(msvcrt, index) - dll.base) as usize;
        assert_eq!(image.data[stub], 0xE9, "a JMP");
        let rel = u32::from_le_bytes(image.data[stub + 1..stub + 5].try_into().unwrap());
        assert_eq!(stub as u32 + 5 + rel, rva);
        // The variables start after it.
        assert!(data_rva(dll) >= rva + code.len() as u32);
    }

    /// A program that measures KERNEL32, as Monaco Grand Prix Racing
    /// Simulation 2 does before it looks for its CD, finds the size of
    /// Windows' own in the header and each export in `.text`, which ends
    /// where that of Windows does (fixtures/probe-dll-image-layout). Each
    /// still runs its function, and the stubs Rust knows the addresses of
    /// stay in the first section.
    #[test]
    fn kernel32_has_the_shape_of_windows_own() {
        use super::super::version::WindowsVersion::*;
        let dll = DLLS[0];
        for (version, code, data, data_base, size, text_end) in [
            (Win95, 0x4_A200, 0x1_AC00, 0x4_C000, 0x6_8000, 0x4_9548),
            (Win98Se, 0x5_6000, 0x1_8A00, 0x5_9000, 0x7_3000, 0x5_5905),
        ] {
            let image = image(0, version);
            let pe = image.u32_at(0x3C).unwrap();
            assert_eq!(image.u32_at(pe + 0x1C).unwrap(), code);
            assert_eq!(image.u32_at(pe + 0x20).unwrap(), data);
            assert_eq!(image.u32_at(pe + 0x30).unwrap(), data_base);
            assert_eq!(image.headers.size_of_image, size);
            assert_eq!(image.data.len(), size as usize);
            let exports = image.exports().unwrap().unwrap();
            for (i, api) in dll.apis.iter().enumerate() {
                let low = (stub_address(0, i) - dll.base) as usize;
                assert_eq!(low, 0x1000 + 8 * i);
                if api.ordinal == 0 || !super::super::version::exports(version, dll.name, api.name)
                {
                    continue;
                }
                let pe::ExportTarget::Rva(rva) = exports.by_name(api.name).unwrap().target else {
                    panic!("{} is forwarded", api.name);
                };
                assert!((0x9000..text_end).contains(&rva), "{} at {rva:X}", api.name);
                let bytes = &image.data[rva as usize..];
                match api.conv.code() {
                    Some((code, _)) => assert_eq!(&bytes[..code.len()], code, "{}", api.name),
                    None => assert_eq!(bytes[..8], image.data[low..low + 8], "{}", api.name),
                }
            }
        }
    }

    #[test]
    fn stub_id_is_dll_index_and_function() {
        let dinput8 = ORDER.iter().position(|n| *n == "DINPUT8.DLL").unwrap();
        assert_eq!(id(dinput8, 26), (dinput8 as u32) << 12 | 26);
        assert_eq!(id(34, 26), 0x2_201A);
        assert_eq!(split(0x2_201A), (34, 26));
    }

    #[test]
    fn ole32_menu_exports_follow_the_saved_vtables() {
        let d = find_dll("OLE32.DLL").unwrap();
        let base = DLLS[d].base;
        // The image through CoFileTimeNow uses these vtable addresses.
        let vtables = [
            0x1588, 0x159c, 0x15c0, 0x15f8, 0x1620, 0x1668, 0x16a0, 0x16bc, 0x1718,
        ];
        for (i, offset) in vtables.into_iter().enumerate() {
            assert_eq!(vtable_address(d, i), base + offset);
        }
        // IOleAdviseHolder's vtable, the first after the appended stubs,
        // which the advise holder in a state saved in Demise's town points
        // at. CreateBindCtx's stub comes after it, and the vtables of the
        // functions from there on after theirs. A function appended to
        // OLE32 would move those, and needs a layout that puts new stubs
        // after them.
        assert_eq!(vtable_address(d, 9), base + 0x17b0);
        assert_eq!(stub_address(d, 191), base + 0x17d8);
        for (i, offset) in [(10, 0x1948), (11, 0x197c), (12, 0x1998), (13, 0x19b4)] {
            assert_eq!(vtable_address(d, i), base + offset);
        }

        let image = image(d, super::super::version::WindowsVersion::Win98Se);
        let exports = image.exports().unwrap().unwrap();
        for (name, ordinal, rva, args) in [
            ("CoFileTimeNow", 22, 0x1580, 1),
            ("OleCreateMenuDescriptor", 181, 0x1740, 2),
            ("OleDestroyMenuDescriptor", 183, 0x1748, 1),
        ] {
            for entry in [exports.by_name(name), exports.by_ordinal(ordinal)] {
                assert!(matches!(entry.unwrap().target, pe::ExportTarget::Rva(at) if at == rva));
            }
            let api = DLLS[d].apis.iter().position(|a| a.name == name).unwrap();
            let at = rva as usize;
            assert_eq!(
                &image.data[at..at + STUB as usize],
                &stub(id(d, api), args, Conv::Stdcall)
            );
        }
    }

    /// DPNET's peer, lobbied application, address, client and server
    /// vtables stay where main's 120 functions put them, which the objects
    /// of a state saved before the NAT helpers' functions point at, and the
    /// NAT helpers' stubs and vtable come after them.
    #[test]
    fn dpnet_nat_helper_functions_follow_the_saved_vtables() {
        let d = find_dll("DPNET.DLL").unwrap();
        let base = DLLS[d].base;
        let vtables = [0x13C0, 0x1454, 0x1484, 0x14DC, 0x1534];
        for (i, offset) in vtables.into_iter().enumerate() {
            assert_eq!(vtable_address(d, i), base + offset, "vtable {i}");
        }
        let first = DLLS[d]
            .apis
            .iter()
            .position(|a| a.name == "NatHelp_QueryInterface")
            .unwrap();
        assert_eq!(first, 120);
        // The server's 34 methods end at 15BCh; the appended stubs start
        // at the next stub's place, and the NAT helpers' vtable after the
        // 16 of them.
        assert_eq!(stub_address(d, first), base + 0x15C0);
        assert_eq!(vtable_address(d, 5), base + 0x15C0 + 16 * STUB);
        let (at, _) = appended_code(d).unwrap();
        assert_eq!(at, base + 0x15C0);
    }

    #[test]
    fn unknown_message_names_the_module_and_the_table_entry() {
        let text = unknown_message(0x2_201A, Some("DINPUT8.DLL"));
        assert!(text.contains("02201Ah"), "{text}");
        assert!(text.contains("from DINPUT8.DLL"), "{text}");
        assert!(text.contains("DLL index 34 is WOW32.DLL"), "{text}");
        assert!(text.contains("no function 26"), "{text}");
        assert!(unknown_message(0x2_201A, None).contains("outside any module"));
    }

    /// Every DLL and every function has an id of its own, below the
    /// missing functions' stubs: none takes another's id or theirs.
    #[test]
    fn every_dll_and_table_fits_its_field() {
        assert!(DLLS.len() <= MAX_DLLS, "{} DLLs", DLLS.len());
        for (d, dll) in DLLS.iter().enumerate() {
            assert!(dll.apis.len() <= MAX_APIS, "{} has {}", dll.name, dll.apis.len());
            for a in [0, dll.apis.len().saturating_sub(1)] {
                assert_eq!(split(id(d, a)), (d, a), "{}", dll.name);
                assert_eq!(api(id(d, a)).map(|(dll, _)| dll.name), Some(dll.name));
            }
        }
        assert!(id(MAX_DLLS - 1, MAX_APIS - 1) < super::super::FIRST_MISSING);
    }

    /// A DLL past the 56 that 16-bit ids had room for, and the last one
    /// the ids have room for, keep their own ids through the decoding of
    /// `call`, the messages and the trap's name.
    #[test]
    fn a_dll_past_the_56th_keeps_its_ids() {
        for (dll, function) in [(56, 0), (57, 3), (MAX_DLLS - 1, MAX_APIS - 1)] {
            let id = id(dll, function);
            assert_eq!(split(id), (dll, function));
            assert_eq!(
                super::super::id_range(id),
                super::super::IdRange::Function,
                "{id:06X}h"
            );
            assert_eq!(super::super::trap(id)[2..], id.to_le_bytes()[..3]);
            let text = unknown_message(id, None);
            assert!(text.contains(&format!("DLL index {dll} ")), "{text}");
            assert!(text.contains(&format!("no function {function})")), "{text}");
            let name = super::super::trap_name(id, false);
            assert!(!name.contains("missing"), "{name}");
            if let Some((found, api)) = api(id) {
                assert_eq!(found.name, DLLS[dll].name);
                assert_eq!(found.apis[function].name, api.name);
                assert_eq!(name, format!("Win32 {}", function_name(id).unwrap()));
            } else {
                assert_eq!(name, format!("Win32 {id:06X}h"));
            }
        }
    }

    #[test]
    #[should_panic(expected = "past the 256th")]
    fn a_dll_past_the_ids_fails_loudly() {
        id(MAX_DLLS, 0);
    }

    #[test]
    #[should_panic(expected = "past a DLL's 4096th")]
    fn a_function_past_the_ids_fails_loudly() {
        id(0, MAX_APIS);
    }

    /// A Conv::Loop stub jumps back to its trap; the others return.
    #[test]
    fn stubs_hold_the_trap_and_its_return() {
        let id = 0x12_3456;
        let trap = [0xFE, super::super::TRAP, 0x56, 0x34, 0x12];
        assert_eq!(stub(id, 0, Conv::Cdecl)[..5], trap);
        assert_eq!(stub(id, 0, Conv::Cdecl)[5..], [0xC3, 0x90, 0x90]);
        assert_eq!(stub(id, 2, Conv::Stdcall)[5..], [0xC2, 8, 0]);
        let looped = stub(id, 0, Conv::Loop);
        assert_eq!(looped[5..7], [0xEB, (-7i8) as u8]);
        assert_eq!(7 + (looped[6] as i8) as i32, 0, "the JMP lands on the trap");
    }

    /// The table of vtables' addresses gives each vtable the address its
    /// layout puts it at, and an address back the first vtable there, as
    /// a search of the list in order would.
    #[test]
    fn vtable_table_matches_the_layout() {
        for (i, d) in DLLS.iter().enumerate() {
            for v in 0..d.vtables.len() {
                let address = d.base + CODE_RVA + vtable_offset(d, v);
                assert_eq!(vtable_address(i, v), address, "{} vtable {v}", d.name);
                let first = (0..d.vtables.len())
                    .find(|&w| d.base + CODE_RVA + vtable_offset(d, w) == address);
                assert_eq!(vtable_at(i, address), first, "{} vtable {v}", d.name);
            }
            assert_eq!(vtable_at(i, d.base), None, "{}", d.name);
        }
    }
}
