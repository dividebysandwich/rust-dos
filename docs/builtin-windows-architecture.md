# The built-in Windows: architecture

rust-dos runs DOS programs without a copy of DOS: its DOS is written in
Rust and is part of the emulator. The built-in Windows does the same for
Windows 95 and 98 programs (`src/win32/`) and Windows 3.1 programs
(`src/win16/`): their system DLLs are written in Rust, on top of the
built-in DOS and the emulated machine, and a program starts from the DOS
prompt. No Windows files are involved. The target is games from about
1995 to 1999: Win32 programs that use DirectX 3 to 6 (DirectDraw,
Direct3D immediate mode, DirectSound, DirectInput), WinMM and Glide, and
the setup programs that install them.

This page describes how the subsystem is built. How to use it, and what
a player sees differ from Windows 98, is in
[builtin-windows.md](builtin-windows.md); which games run is in
[compatibility.md](compatibility.md#windows-games-on-the-built-in-windows).

The built-in Windows subsystem was designed and implemented by
[kibertoad](https://github.com/kibertoad).

## The approach

The Win32 DLLs are written in Rust on the emulated machine, as the
built-in DOS is, with a PE loader and stub DLLs that trap into the
emulator. The other ways to run Win32 programs were to emulate a Linux
that runs Wine, as Boxedwine does, or to run Wine's PE DLLs as guest
code on Rust implementations of Wine's internal system call table. The
first brings a Linux system call layer and a large userland, and Wine's
Direct3D would need the host's OpenGL or Vulkan from inside the guest,
past the emulated hardware, so save states, the web build and libretro
would each need their own answers; it is also NT's behaviour, not 9x's.
The second ties the emulator to an interface Wine changes between
releases. Wine's DLLs still run as guest code at the edges of the API
(see "Wine's DLLs as guest code").

The built-in Windows builds on what the emulator has:

- **The CPU** runs 32-bit protected mode with paging, and the dynamic
  recompiler engages on flat 32-bit code.
- **Service traps** let guest code call Rust (`is_service_trap` and
  `service_trap` in `src/exec.rs`). The DPMI host (`src/dpmi/`) was the
  model: a protected-mode environment built by Rust code, its tables in
  extended memory, its clients at CPL 3, with a save state section.
- **The DOS layer** (`DiskController`, `hostfs`, archives, CD images,
  MSCDEX) gives KERNEL32 its drives, and stays underneath as real DOS
  did under Windows 95.
- **The emulated hardware** carries the output: DirectDraw and GDI draw
  on the SVGA card's or the 3dfx card's video memory, Glide and Direct3D
  on the emulated Voodoo, DirectSound and wave audio feed the mixer, and
  MIDI goes to the MPU-401's synthesizers. Every frontend (SDL,
  libretro, web), save states, rewind, screenshots and recording work
  with it as with DOS programs.

## Starting a program

When DOS loads an EXE, `Cpu::load_executable` (`src/cpu/mod.rs`) hands it to
`win32::prepare` (`src/win32/mod.rs`). With `builtin_windows` on, a PE file
doesn't run its DOS stub: the program starts at a trap in the ROM (`START`),
which makes its process (`loader.rs`). That takes a block of extended memory
for the process's pages and tables, maps the built-in DLLs and the program
where Windows 95 has them, and goes on in protected mode at level 3 at the
program's entry point (`system.rs`). ExitProcess goes back to real mode and
ends the DOS process with INT 21h AH=4Ch, so the shell or the program that
started it goes on. A Windows 3.1 program (an NE file that the `crates/ne`
parser can read and that isn't for OS/2) starts as a Win16 task, or, if it
is InstallShield's setup launcher, as the 32-bit engine it would have
started (`launcher.rs`). A program that a DOS program or a batch file
starts, which a Windows program started, joins the Windows programs that
run ([Windows programs from a DOS
program](#windows-programs-from-a-dos-program)). The DOS stub runs instead
under a virtual-8086 monitor of the guest's own (EMM386, or a booted
Windows' DOS box), and when real-mode code that a Windows program called
starts the program.

The state is a `Bus` field, `win32`, kept in save states in a section of
its own (`W32 `). The parts that need no CPU or bus are workspace crates
with their own tests: `crates/pe` parses PE files, `crates/ne` NE
files, and `crates/installshield` reads installer archives.

The main files of `src/win32/`:

```text
mod.rs        the state, starting a process, the ROM's traps
loader.rs     processes and DLLs: mapping, relocations, imports, TLS
stubs.rs      the built-in DLLs' images and their function tables
ordinals.rs   tests: the tables have Windows 98 SE's ordinals
trace.rs      the API trace
memory.rs     physical pages, page tables, the arenas
heap.rs       heaps
system.rs     descriptor tables, the TSS, interrupts and exceptions
realmode.rs   real-mode code run for a protected-mode program
thread.rs     guest threads and their scheduler
object.rs     kernel objects and handles
call.rs       calls from the system into the program
task.rs       USER32 and GDI32 functions that call into the program
seh.rs        structured exceptions
registry.rs   the registry
boot.rs       the session's start: TEMP, Program Files, WININIT.INI, RunOnce
dll_files.rs  the built-in DLLs and NOTEPAD.EXE as files in C:\WINDOWS
screen.rs     the display adapter as the built-in Windows drives it
kernel32/ user32/ gdi32/ advapi32.rs ole32/ comctl32/ comdlg32/ shell32/
ddraw/ dsound/ dinput/ dplayx/ dmusic/ glide/ d3d8/ opengl32/ winmm/ vfw/
```

## Machine state while a Win32 program runs

Rust builds the protected-mode environment itself, as the DPMI host
does, but with paging on (`system.rs`, `memory.rs`):

- Flat code and data selectors at CPL 3 for the program, and a
  per-thread selector in FS for the TIB (`fs:[0]` exception chain,
  `fs:[18h]` self pointer, stack bounds).
- Page tables laid out like Windows 95's: the program's private arena
  from 4 MB to 2 GB, the shared arena (system DLLs, memory-mapped files)
  from 2 GB to 3 GB, the system's above. The system DLLs' images are
  where Windows 95 has them (KERNEL32 at `BFF70000h`), because games and
  copy protections check for a KERNEL32 above 2 GB to tell 9x from NT.
  Paging lets `VirtualAlloc` reserve more than the machine has, as games
  do, and commit pages on demand. Physical pages come from extended
  memory, taken from the XMS pool when the first process starts.
- An IDT whose gates lead to service traps in the ROM. Hardware
  interrupts go to their real-mode handlers (the BIOS's, DOS's, resident
  programs') as under Windows 95, through `realmode.rs`.
- A TSS whose I/O permission bitmap leaves every port open, as Windows
  95 leaves those no driver of its own claims. Some games read the
  joystick port or check the Sound Blaster themselves.

## Calling Rust from the program

The system DLLs are real PE images that Rust writes into guest memory:
DOS header, PE header, sections, an export directory with names and
ordinals, and a code section of stubs (`stubs.rs`):

```text
GetTickCount:  FE 3E 04 00 00  service trap, function 000004h
               C3              ret       (no arguments, or cdecl)
Sleep:         FE 3E 05 00 00
               C2 04 00        ret 4     (stdcall, one argument)
```

KERNEL32's image also has measures of Windows' own (`stubs::Shape`, from
`fixtures/probe-dll-image-layout`): the header's SizeOfCode and
SizeOfImage, and a `.text` section that ends where Windows' does and
holds every export, though not at Windows' addresses. Monaco Grand Prix
Racing Simulation 2 measures the image before it looks for its CD. Each
exported function so has two stubs with the same id: the one its export
points at, and one in the first section, `_FREQASM`, whose address Rust
works out and which has the same place in older saved states. The pages
of zeros take no physical memory until a program reads them.

The trap reads the arguments off the guest stack, runs the Rust
function, sets EAX (and EDX), and execution continues with the `RET`.
Its id is the three bytes after `FE 3E`, low byte first, in ranges set
out in `src/win32/mod.rs`:

| Ids | What traps with them |
|---|---|
| 000000h to 0FFFFFh | a built-in DLL's function: the DLL's place in `stubs::DLLS` (8 bits, 256 DLLs) above the function's place in its table (12 bits, 4096 functions); a 16-bit system module's functions in 16-bit code |
| 100000h to 1FFFFFh | the stub of a function a built-in DLL doesn't have yet, by its place among the process's (at most 4096) |
| F00000h on | the system's traps in the ROM: the kind in the second byte, the IDT's vector or the callback's slot in the low one |

A DLL or a table past what its field holds stops the emulator at
`stubs::id`, and a process that needs more stubs of missing functions
than it has room for doesn't load, saying so.
`FE 3E` is a trap kind of its own next to the DOS and DPMI ones
(`FE 38` to `FE 3B`); `win32::accepts` takes it only from the stubs of a
running process, and the system's traps only from the ROM. The places
that know the trap kinds each know this one: `is_service_trap`,
`service_trap` and `win32_trap` in `src/exec.rs`, the idle detector's
service checks, the profiler's `Win32` zone and the debugger's trap
names.

The recompiler has a 32-bit program's trap in its blocks, and goes on
after it where the function changed nothing that the code depends on
("What a block holds" in [dynrec.md](dynrec.md)). Each call still runs
Rust code that reads the arguments and checks what changed. A function
that programs call many times a frame and that Windows has as a few
instructions can instead be that x86 code (`Conv::Code`): it goes in the
code section after the stubs and vtables, its export points at it, and
its stub jumps to it, so the recompiler translates it with the program's
code. MSVCRT's `_ftol` is Windows 98 SE's: it sets the control word to
chop, stores the integer with `FISTP` and puts the control word back.
Its Rust function stays for states saved when it was a trap, whose
memory still has that stub. `_EH_prolog`, which Visual C++ 6 code calls
at the start of a function to make its C++ exception frame, is code too:
Wine's nine instructions, which push the frame on the caller's stack and
return with ESP and EBP moved, leaving the registers and stack as
Windows' ten do. It has been code since the DLL had it, so no state
holds a trap for it, and its Rust function is `stubs::never_a_trap`,
which ends the program as a call of an unknown function does.
`_chkesp`, which code built with `/GZ` calls with the flags of a check
of ESP, is code for the same reason as `_ftol`, and because it raises
its breakpoint in the program's own context, with the frame Windows 98
SE's builds.

Code that needs the DLL's variables is `Conv::CodeVars`: its `Fixup`s
name the places in the code that hold a variable's address, which the
image builder writes there. DDRAW's `IDirectDrawSurface::IsLost`, which
Beasts and Bumpkins calls 150,000 times a second, answers from a cache
in DDRAW's variables, 1024 slots of one dword each: the interface, with
bit 0 set when the answer was `DDERR_SURFACELOST`, so that one read
gives both and no other thread can come between them. It traps to its
Rust function only for an interface its slot doesn't hold, which fills
the slot; states saved when IsLost was a trap keep their trap stub and
have no cache. A surface lost, restored or released empties the cache of
every process (`forget_is_lost`), so a cached answer is always the one
the trap would give.

Because the DLLs are real images, `LoadLibrary`, `GetProcAddress`,
`GetModuleHandle`, programs that walk export tables, data exports and
the debugger all work on them like on any DLL. retrowin32, which solves
the same problem in Rust, found that fake addresses in the import table
break exactly these; its code is Apache-2.0 and isn't used, only that
finding. DirectX objects are COM objects whose vtables are data in the
stub images, pointing at stubs (`com.rs`).

D3DRM exposes the three Retained Mode root interfaces. Each has a
separate reference count. QueryInterface for IUnknown returns the
first, even after its count reached zero while another interface was
still held. The original interface links to the two newer ones through
its object ID. All three live in guest memory. See
`fixtures/probe-d3drm-identity`.

CreateFrame returns the frame interface matching the root version.
All views of a frame share a count. The parent holds a reference to
each child. When the parent dies, a surviving child becomes the scene
root for its descendants. GetScene walks the parent links. See
`fixtures/probe-d3drm-frames`.

What a frame holds beyond its links and its matrix (colors, material
mode, visuals, the place in the scene that Windows worked out last) and
a viewport's projection are in the process's host state,
`d3drm/scene.rs`, by the object's address. A viewport looks from the
last place worked out for its camera, which a later change of the
matrix doesn't move by itself. See `fixtures/probe-d3drm-scene`.

A Render of a scene with the program's own visuals is a task
(`d3drm/render.rs`), since it calls the program between the meshes. The
frames' places, the lights and what the device had before are kept
beside the task, so that a function can change the scene or Render
itself. See `fixtures/probe-d3drm-user`.

The frame views share a local transform. Frame3 can read the world
transform or specify a reference frame. A child that outlives its
parent keeps its world transform. Like Windows, the built-in works out
the child's local matrix again from that and the parent's last world
transform, so a parent with a collapsed axis flattens the child too.
Before changing a frame, reserve guest heap storage for it and its
descendants, starting at the leaves. New children of a frame with
storage also get their blocks before attachment. Release can then
detach even a deep hierarchy without allocating guest memory.

CreateLight and CreateLightRGB return a light with one count shared by
all its interfaces. A frame retains each light once. Adding it to a
different frame transfers that reference. The list links live in the
lights so the layout of older frames stays unchanged. See
`fixtures/probe-d3drm-frames`.

CreateDeviceFromD3D wraps an immediate-mode device. Each viewport
keeps a camera and a weak link to the device wrapper. The DLL's
viewport list lets the last device release clear just that wrapper's
links. The viewport interfaces share one reference count and one
application value. CreateDeviceFromSurface makes the immediate-mode device
itself, and a depth buffer where the surface has none. The end of a device
and that of a viewport are one task (`d3drm/viewport.rs`), since both call
the program's functions. See `fixtures/probe-d3drm-device` and
`fixtures/probe-d3drm-viewport`.

A mesh builder's faces are its own. The object of a face, which a program
gets from CreateFace or GetFaces, names the builder and the face's number,
and the builder doesn't hold it. See `fixtures/probe-d3drm-builder`. The
names from SetName are in `d3drm/scene.rs`, by the object's address, for
every kind of object. See `fixtures/probe-d3drm-objects`.

A mesh, a texture or a material is a block of interfaces in guest
memory. Its reference count, groups, vertices and callbacks are host state
(`d3drm/visual.rs`). When its last reference goes, a task runs the
program's destroy callbacks before the block is freed. A viewport's
Render (`d3drm/render.rs`) lights the vertices itself and draws the
groups through the program's immediate-mode device, whose transforms,
viewport and texture it puts back, which is rust-dos's choice. The render
states stay as the probe's log has them. A texture's pixels go into a
DirectDraw surface when it is first drawn, after Changed, and when the
texture quality starts or stops to want mipmaps. They come from the
program's image, or from the surface that the texture was made from and
holds references of. A material's highlight goes into the vertices'
specular color (`d3drm/material.rs` has the object). Pick
(`d3drm/pick.rs`) looks for the point in the scene itself and draws
nothing. Update callbacks still report missing calls. See
`fixtures/probe-d3drm-meshes`, `fixtures/probe-d3drm-render`,
`fixtures/probe-d3drm-surfaces` and `fixtures/probe-d3drm-objects`.

Each Render also gives the scene's lights to the immediate mode, the
ambient ones as the device's light state and the others as lights in the
viewport, since a user visual's function can have Direct3D light its
vertices. See `fixtures/probe-d3drm-user`.

`d3drm/frame/place.rs` sets a frame's place, turn and motion in another
frame's space. The scene's fog is worked out for each vertex by its
distance along the camera's axis, and goes to the device in the alpha of
the specular color, so a table that the program chose isn't read. See
`fixtures/probe-d3drm-places`.

A mesh builder (`d3drm/builder.rs`) keeps points, normals and faces apart,
and CreateMesh makes groups of them, one for each look that faces have.
Load reads the first mesh of an X file (`d3dxof/mesh.rs`) by the ids of
the file's templates. The program's function for textures runs as a task.
A builder among a frame's visuals is drawn from groups of its own, which
are made again after it changes. See `fixtures/probe-d3drm-builder`.

The viewport and light methods and tables occupy a second read/execute
section after the data and exports. On restore the loader backs the
extra page inside the DLL's existing image reservation. When the page
already holds viewport methods, the loader fills missing light entries
in its unused tail. The mesh builder's methods and tables, for which that
page had no room, start a third section on the page behind it, which the
loader adds in the same way. Earlier code, tables and variables keep
their guest addresses.

Functions are declared in Rust tables, one entry each: name, ordinal,
argument count, calling convention, handler. The ordinal is the one the
export directory gives the function, and it is Windows 98 SE's, so a
program that imports a function by its ordinal gets the one it would on
Windows 98. The tests in `src/win32/ordinals.rs` hold the tables to
lists `tools/win98_ordinals.py` made from the DLLs on the Windows 98 SE
CD (DirectX 6.1's DDRAW, DSOUND and DINPUT among them). KERNEL32 also
has, under their ordinals, functions Windows 98 exports by ordinal only:
VxDCall0 to VxDCall8 (1 to 9) and LoadLibrary16, FreeLibrary16 and
GetProcAddress16 (35 to 37), which SafeDisc's loader imports that way.
A function Windows 98 doesn't have is numbered after Windows' last
ordinal, and a function the built-in DLL doesn't have keeps no ordinal
of Windows': an import of it by ordinal binds to the missing-function
stub below, as an import by name does.

A missing function is bound to a stub that logs `dll!name` with its
arguments and ends the program with a message saying which function it
needed, so the log of a game that fails says what to write next. The
trace of every call (`trace.rs`, like Wine's `+relay`) goes to the log
and to the debug server.

### Function tables only grow at their ends

A function's id, which its stub's trap carries, is its DLL's place in
`DLLS` and its own in the DLL's table, apart from its ordinal, and its
stub is at that place in the image. Saved states keep the stubs in
memory and programs keep their addresses, so tables are only added to
at their ends: `src/win32/stub_tables.txt` holds the order every
built-in DLL's and 16-bit system module's table has had, and the DLLs'
variables with their sizes, and a test fails on an entry inserted,
moved or taken out (`stub_tables.rs`). The entries inserted before
that test went in since the W32 section's version 71 (KERNEL32's,
USER32's, GDI32's and the 16-bit USER's, listed in `INSERTED`) are
mended in states saved before them. Such a state's image keeps its
order, its stubs trap with the ids their functions have now, and the
functions it lacks get stubs after its code. Every address Rust works
out for a function of a mended DLL follows the running process's image
(`stub_tables::address`), and a process started after the load maps the
same image, since the system's window classes and Program Manager's
window hold its addresses for every process. The few KERNEL32 stubs the
system uses before a process runs are before the first insertion
(`fixed_address`).

A change that adds a function, a variable or a DLL puts it at the end
of its table (or of `DLLS` or `MODULES`) and records it in
`stub_tables.txt`. For a small addition, append the matching snapshot
lines directly. To generate them locally when needed, run this command.
It writes new lines only after checking that no entry has moved:

```sh
RUST_DOS_BLESS_STUB_TABLES=1 cargo test --lib stub_tables
```

A DLL's COM vtables follow its stubs, so a function added to a DLL that
has some moves them, while the objects of older saved states point at
the old place. The table test doesn't see that. Such a change also adds
the counts of functions and vtables before it to `stubs::legacy_layouts`,
which puts the new stub after the vtables, and the DLL to the list in
`stub_tables::mend_process` that gives older images the stub.

CI runs these tests in the Linux AArch64 job's early **Check the built-in
function tables** step. Let that step check routine changes. It names
missing snapshot lines and misplaced, removed or resized entries in the
run's summary. It also checks main's `stub_tables.txt`
(`RUST_DOS_STUB_TABLES_BASE` names the file), which finds an entry put
into the middle of both the table and the file. If CI reports a failure
after merge, fix it in a follow-up on main.
Run `cargo test --lib stub_tables` locally when you need to investigate
a failure. When main and a branch both add to one table, keep main's
entries first and the branch's after them in the Rust table and in
`stub_tables.txt`.

## Calling the program from Rust

Window procedures, enumeration callbacks, `timeSetEvent`, DLL entry
points and exception handlers call into the program. A Rust function
can't keep its stack frame across that: the program may switch threads,
and a save state must be possible at any instruction. So no Rust frame
lives across a guest call.

Instead the call is a frame on the program's stack, its return address
the stub of `CallReturn`, and a `Call` in the thread's list that says
what runs when it returns: `then`, a function in `THENS`, with the data
it needs (`call.rs`). The USER32 and GDI32 functions that call into the
program as they go (CreateWindowExA sends messages one after another,
DispatchMessageA calls a window procedure, hooks and enumeration
functions call callbacks) are tasks: functions written as steps, each of
which does its part and says what comes next, a call into the program
and the step that goes on when it returns, or the value the function
returns (`task.rs`). The state between steps is on the guest stack and
in Rust tables of plain data, which the save state covers.

A VxD that a program loads from its file (CreateFileA of
`\\.\NAME.VXD`) is guest code too, which runs at level 0 (`vxdldr.rs`).
The loader reads the LE file, puts its objects in the system arena with
their fixups applied, and links its DDB into VMM's list and a DeviceInfo
into VXDLDR's. Sys_Dynamic_Device_Init, DIOC_OPEN, each DeviceIoControl,
DIOC_CLOSEHANDLE and Sys_Dynamic_Device_Exit call its control procedure
(`system::enter_vxd`), which returns to an `INT 20h` at the start of
VMM's code. The program's thread waits in the function meanwhile, and
the step that goes on when the procedure returns is kept in the thread
(`Thread::vxd_call`), so a state saved while it runs goes on. The VxD's
calls of VMM's services come through `INT 20h` as from any level 0 code;
those the built-in Windows has in Rust are listed in
`RUST_VMM_SERVICES`. An INT 3 in level 0 code goes on with the next
instruction, with the registers and flags as they were, as Windows 98
SE does with no debugger loaded (`fixtures/probe-ring0-int3/`); any
other exception there ends the program.

## Threads

Guest threads are saved CPU contexts, switched on one host thread
(`thread.rs`). A thread that blocks (`WaitForSingleObject`,
`GetMessage`, `Sleep`) is switched out at once; one that runs gives way
to another that is ready when its turn ends, because games spin on flags
that another thread sets. A turn ends at the fourth of Windows 98's 5 ms
timer ticks after it began, an event of the machine's clock of its own,
as the BIOS's timer interrupt comes only every 55 ms. There are no host
threads, so the web build works, and runs stay deterministic.

An APC that `QueueUserAPC` queues waits in its thread's list until the
thread waits alertably (`SleepEx`, `WaitForSingleObjectEx` or
`WaitForMultipleObjectsEx` with the flag). That wait calls the APCs as
calls into the program (above), then returns `WAIT_IO_COMPLETION`. A
thread that already waits alertably stops waiting, and its context goes
back to the trap of the function it waits in, which runs again and finds
the APC.

## Exceptions

A fault at CPL 3 (#GP, #PF on an uncommitted page, #DE, INT 3) reaches
Rust through the IDT. A page fault on a reserved page that should be
committed (stack growth, guard pages) is handled there. Others, and
RaiseException, become an `EXCEPTION_RECORD` and a `CONTEXT` on the
thread's stack, and the handlers on the `fs:[0]` chain are called one
after the other as Windows' dispatcher calls them, through `call.rs`,
until one continues the program or none is left; then the filter of
SetUnhandledExceptionFilter gets its say (`seh.rs`). MSVC's
`_except_handler3` and C++ exceptions run as the program's own code on
top of that.

MSVCRT also has the C++ classes and run-time type information of Visual
C++ 6's runtime (`msvcrt/cxx.rs`): `exception`, `bad_cast`,
`bad_typeid` and `__non_rtti_object` with their exported vtables,
`type_info`, and `__RTDynamicCast`, `__RTtypeid` and `__RTCastToVoid`,
which walk the program's complete object locators and class
hierarchies. The exceptions they throw are raised as
`_CxxThrowException` raises them, with the object below the caller's
return address, so the program's catch blocks take them. The type
descriptors, hierarchies and throw information of the runtime's own
classes are in the DLL's data section. `type_info::name` and
`__unDName` undecorate names with a port of Wine's `undname.c` (LGPL
2.1 or later), with the spacing and the names Microsoft's undecorator
of Visual C++ 6 gives and gives up on (`msvcrt/undname.rs`, tested
against that DLL's results in `undname_vc6.txt`).

## Files, registry and version

- Paths go to `DiskController`'s drives, so a program sees the same C:
  and D: as under the built-in DOS, CD images included (`GetDriveType`
  says CD-ROM, `GetVolumeInformation` gives the label the CD check
  wants).
- Host drives keep the host's names, which are the long ones Windows 95
  shows, and KERNEL32 uses them (`kernel32/path.rs`). Names on disk
  images and CDs are 8.3 alone. While a Windows program runs, `INT 21h`
  AX=71xxh gives the long file name functions of Windows 95's VFAT on
  the same names (`src/interrupts/lfn.rs`); a Win16 task's calls go
  there through the transfer buffer (`src/win16/dos.rs`). The built-in
  DOS alone answers 7100h, as plain MS-DOS 7 does.
- The registry is a tree in Rust (`registry.rs`), the system's, shared
  by the processes and kept in save states. It is seeded with the keys
  games read (`HKLM\Software\Microsoft\Windows\CurrentVersion` with
  VersionNumber and a ProductId, DirectX's version, the display
  settings, the user and computer names) and kept on drive C: as
  `C:\REGISTRY.REG`, a REGEDIT4 file. A program's first registry call
  reads the seed with the file's keys and values over it; changes are
  written back when a key is closed or flushed and when the last process
  ends. Setting a value to what it holds is no change, except after a
  failed save or the load of a save state, until the next save: the file
  may have other data then. After a close's or a flush's save failed,
  closing a key tries again only once a value is set, something else
  changes or a save state is loaded; a flush and the end of the last
  process always try. After an import or another change that is saved at
  once failed to save while a process runs, the next close tries too.
  Without a writable C: the registry lasts until the last process ends.
  A game's profile brings its keys as a .reg file, which the same import
  puts in (`[-key]` and `"name"=-` delete).
- What a setup program leaves for the next boot runs at the start of a
  session, which is the built-in Windows' boot (`boot.rs`): first the
  `[rename]` section of `C:\WINDOWS\WININIT.INI`, whose `NUL=file` lines
  delete files and `new=old` lines put one file in another's place,
  after which the file is renamed to `WININIT.BAK`, as WININIT.EXE does;
  then the commands of HKLM's RunServicesOnce, HKLM's RunOnce and HKCU's
  RunOnce, each value deleted as its command starts. The commands run
  one at a time, each to the end of what it started, and the program DOS
  started comes after them, with its exit code for DOS. A restart
  (`ExitWindowsEx` with `EWX_REBOOT`) boots as soon as the session's
  last process has ended, and the DOS prompt comes back after the
  commands. Both kinds of work are files on drive C:, so work left when
  the emulator was closed runs at the next session.
- A hard disk that is a host folder has no size of its own, so its free
  space is made up: between 2.75 and 3.75 GB through
  `GetDiskFreeSpaceExA` (`kernel32/win98.rs`), and at most just under 2
  GB through `GetDiskFreeSpaceA` (`kernel32/disk.rs`), as Windows 95 and
  98 give a real disk's space. It drops as files are written. DOS's own
  answer for such a drive is 512 MB to 1 GB, in the 16-bit counts of
  INT 21h AH=36h and a FAT16 disk's 16 KB clusters, too little for some
  setups that check the space they need.
- `GetVersion` and `GetVersionEx` say Windows 95 (4.0.950, platform 1), or
  with `windows_version=98` Windows 98 (4.10.1998) and with
  `windows_version=98se` Windows 98 SE (4.10.2222, " A "), as do the
  registry's version values and MSVCRT's `_osver`. Internet Explorer's key
  (`HKLM\Software\Microsoft\Internet Explorer`) follows the setting too,
  over `C:\REGISTRY.REG`: Windows 95 OSR2.5's Internet Explorer 4
  (4.72.2106.8) under 95 and Windows 98 SE's Internet Explorer 5
  (5.00.2614.3500) under 98 SE (`fixtures/probe-ie-version`), and 98 SE's
  under 98 too, which no probe covers (#4333), all from English editions
  (#4335). A key a program changed stays, unless it has none of `Version`,
  `IVer` and `Build`, which gets the seed back, or holds all of the other
  setting's values and none of the names only this setting's have, which
  gets this setting's (#4334). Under 95 the built-in Windows still has none
  of the DLLs that OSR2.5's Internet Explorer 4 brings. Under 98 the
  built-in DLLs also export the functions Windows 98 added that games use
  (`version.rs` lists them: USER32's monitor functions, `AnimateWindow`,
  `GetCursorInfo`, KERNEL32's `IsDebuggerPresent`,
  `InterlockedCompareExchange`, `GetFileAttributesExA`, `GetLongPathNameA`
  and others); under 95 a program that imports one doesn't load, as on
  Windows 95, and `GetProcAddress` doesn't find it. The setting is read when
  the first process starts, and kept in save states.
- The system locale is `windows_locale`'s (`nls.rs`): US English by
  default, or one of the other European language editions of Windows
  98 (31 locales of code pages 1250 to 1254 and 1257). One table gives
  each locale's id, its ANSI, OEM and Mac code pages, the character set
  of its fonts and its `GetLocaleInfo` data (`nls/locales.rs`,
  generated by `tools/gen_locales.py` from `tools/locales.txt`, which
  says where the values come from). Every function that turns
  ANSI or OEM bytes into Unicode and back takes the code page from
  there: the conversion functions, the A and W forms of USER32's and
  COMCTL32's text, resources, the case and sort tables, MSVCRT's
  locale. The code pages' tables (`nls/tables.rs`) are generated from
  the Unicode Consortium's mapping files by `tools/gen_code_pages.py`;
  all of them are installed under every locale, so `IsValidCodePage`
  and explicit conversions work for any of them. As with the version,
  the setting is read when the first process starts and kept in save
  states.
- The built-in DLLs are files in the system directory, `C:\WINDOWS\SYSTEM`,
  as Windows has its DLLs there: programs and setups that look for a DLL by
  its file (`CreateFile` or `fopen` for reading, `OpenFile` with `OF_EXIST`,
  `GetFileAttributes`, `FindFirstFile`) find the ones `LoadLibrary` loads
  (`dll_files.rs`). Each file is the DLL's PE image: its headers, sections
  and export directory as it is mapped in a process, with the functions the
  version of Windows has, and the version resource `GetFileVersionInfo`
  gives for it. They are there while the built-in Windows is on, and follow
  the loader's rules: `GLIDE2X.DLL` and `GLIDE3X.DLL` with a 3dfx card alone
  (`voodoo=true`, or a Banshee or Voodoo3 as the display adapter),
  `MSIMG32.DLL`, `SHLWAPI.DLL`, `RICHED20.DLL`, `WININET.DLL`,
  `SHFOLDER.DLL`, `MSXML.DLL`, `SHDOCVW.DLL`, `SETUPAPI.DLL` and
  `WINTRUST.DLL` from Windows 98 on (`loader::from_windows_98`), and a DLL
  that `windows_replaced_dlls` replaces with one of the folder's not at all.
  `URLMON.DLL`, also from Windows 98 on, has no file: the built-in one lacks
  most functions, and a setup has to see that it should copy its own, which
  the loader takes first (`loader::supplied_wins`), as it does an
  `IPHLPAPI.DLL`. `CTL3D32.DLL` is the same.
  The MFC42 fallback (`mfc42.rs`) implements a subset of the ANSI runtime
  for modal dialogs and applications with a main window. Its methods take
  the object in ECX and use the stdcall return sequence for explicit
  arguments on the stack. Callbacks set ECX before calling through the
  program's vtable. Dispatch names stay internal for these ordinal-only
  exports. Objects and CString headers live in guest memory. Sharing
  allocations requires the built-in MSVCRT heap, so a configured replacement
  CRT disables this fallback. The same redistributable's imports apply under
  all versions. A physical MFC42 DLL beside the application, in the guest
  system directory or in the configured `windows_dll_folder` folder takes
  precedence so a setup can supply a fuller runtime.

  The application-name, command parser and modal control paths use
  the Windows 98 SE ANSI runtime (6.0.8447.0) as their reference on
  all three profiles. This does not establish what older native DLLs
  do. USER32.EnableWindow returns the measured nonzero value 8 only
  on the Windows 98 SE profile.

  CWinApp copies even an empty explicit name. AfxWinMain uses the
  title resource or executable stem for a null name. The
  application and module share the string. The ANSI command parser
  invokes virtual ParseParam for each argument. The default method
  fills the standard CCommandLineInfo fields. See the name and
  controls probes in `fixtures/probe-mfc42-*`.

  The modal procedure looks up code-zero commands in the derived
  message map and its ancestors. This covers button clicks and
  posted commands, including inclusive ID ranges for signature 12
  (no arguments). The stock entries call virtual OnOK or OnCancel.
  Ordinal 4234 exports the same map that a stock CDialog returns
  from GetMessageMap. DefDlgProc posts Cancel for WM_CLOSE.

  CreateEx and both kinds of dialog attach the object in a CBT hook,
  before the window's first message (`mfc42/windows.rs`). From then on the
  object's WindowProc gives each message to virtual OnWndMsg, and what
  that doesn't handle to virtual DefWindowProc, which calls the window's
  former procedure. The modal loop is still USER32's, so ContinueModal
  isn't asked. WM_NOTIFY goes to virtual OnNotify, which offers it to the
  control and then calls OnCmdMsg. WM_COMMAND goes to virtual OnCommand.
  It offers the notification to the control's OnChildNotify, then calls
  virtual OnCmdMsg with the command. CDialog::OnCmdMsg passes a command
  with an ID from 8000h to EFFFh that its own maps lack to the parent or
  owner, then to the application, whose stock map has ID_APP_EXIT, or on a
  worker thread to the object that AfxBeginThread returned. The control's
  notifications are dropped while UpdateData runs, and a menu command that
  its update handler disables doesn't run. Colors, scrolling, and the
  messages of owner-drawn items also go to the control first
  (`mfc42/messages.rs`). PostNcDestroy is called last, once the object no
  longer holds a window. See `fixtures/probe-mfc42-routing`,
  `fixtures/probe-mfc42-commands` and `fixtures/probe-mfc42-window-slots`.

  SetWindowPos accepts the four z-order objects exported by ordinal,
  including the one LEGO Island uses to size its configuration dialog.

  The modal loop handles posted OK and Cancel commands and the selector's
  clicks. DDX_Control subclasses the dialog's control until it goes away.
  A value that DDX_Text or a DDV check refuses shows a box, gives its
  control the focus and leaves DoDataExchange, as CDataExchange::Fail
  does without the box. UpdateData then returns FALSE, and a dialog whose
  first exchange fails closes with -1, or Create returns FALSE
  (`mfc42/exchange.rs`). The application destroys its CDialog only after
  DoModal returns. Destroying a still-attached dialog, validation across
  guest exception handlers and allocation failure through
  CMemoryException are unsupported. Dialog templates and strings that the
  application lacks come from the registered extension libraries.

  CImageList and CListCtrl use COMCTL32's image lists and list view
  (`mfc42/lists.rs`). At WM_NCDESTROY, CListCtrl takes away the image
  lists that CImageList objects have, before the control destroys its own.

  When InitInstance succeeds, Run invokes the application's idle and
  message handlers until PumpMessage sees WM_QUIT. The application and
  its windows can inspect messages before USER32 dispatches them. A
  creation hook attaches a CWnd before WM_NCCREATE. Its WindowProc
  looks up handlers in the derived class's message map, then in its base
  classes' maps. `mapped_message` has every signature, as
  `fixtures/probe-mfc42-signatures` measured them. Accelerator tables and
  tooltips are outside this subset.

  Nested window creation shares the thread's creation hook. Child
  centering uses parent client coordinates. The drawing wrappers expose
  virtual GetRuntimeClass and the measured class record fields in
  `fixtures/probe-mfc42-window`. Other virtual drawing calls are
  unsupported. A temporary CDC restores both handles on lookup after
  Detach. The temporary classes follow the 6.00 runtime. Their reported
  identities differ on 4.21.

  A program's settings (`mfc42/profile.rs`) go into the registry under
  the key that it named with SetRegistryKey, and before that into its
  .INI file through KERNEL32's functions. See
  `fixtures/probe-mfc42-profile-write`.

  The remaining `fixtures/probe-mfc42-*` probes check field offsets,
  handle ownership and lookup, string buffers, lists, archives and class
  registration. The fallback follows the Windows 98 SE runtime's CString
  capacities and sharing. The older 4.21 runtime uses exact capacities
  and copies some whole strings.

  `CRTDLL.DLL`, `MSVCRT20.DLL` and `MSVCRT40.DLL` are files of another
  kind (`forwarders.rs`): no stubs, only an export directory whose every
  entry forwards to `MSVCRT.DLL`'s function of the same name.
  `CRTDLL.DLL` also has its own names (`__GetMainArgs`, `_environ_dll`
  and the other `_dll` variables) and its own `_stat` and `_fstat`,
  which the built-in `MSVCRT.DLL` has for it alone. `MSVCRT20.DLL` also
  forwards Visual C++ 2's iostream classes, which the built-in
  `MSVCRT.DLL` has for it alone (`msvcrt/iostream.rs`). The loader loads
  them as DLL files and follows the forwarders, so they are modules of
  their own names.

  The files are writable, as Windows' own are, and show as
  FILE_ATTRIBUTE_ARCHIVE. A file of the same name on C: wins: a game
  that copies its own DLL there has it, and making a file of that name,
  opening one for writing or renaming a file to its name makes the file
  on C:. Deleting one or changing its attributes succeeds and changes
  nothing, and renaming one copies it to C:. `DiskController` shows them
  (`src/disk/system_files.rs`), under the drive's own files, so DOS sees
  them too: `DIR C:\WINDOWS\SYSTEM` and a DOS program's INT 21h list and
  open them, as in a DOS box of Windows 98. A save state opens a file
  that was open again by its path, and once loaded the files are of the
  version of Windows its programs run under. While C: has no
  `WINDOWS\SYSTEM` folder, it and `WINDOWS` show as directories with
  just the DLLs in them, and are made on C: when a program makes a file
  or directory in them; neither can be removed while it holds them.

  The Windows directory has `NOTEPAD.EXE` the same way, which setups run
  to show a readme (`user32/notepad.rs`). It is a PE image the emulator
  builds, a Windows program of its own whose code is a message loop:
  NotepadMain and NotepadWndProc, functions of USER32 that USER32
  doesn't export, read the file the command line names and make the
  window, a multi-line edit control with the file's text. Started by
  WinExec or CreateProcessA, it is a process of its own and stays open
  after the program that started it ends, as on Windows 98.
  `WRITE.EXE`, and `WORDPAD.EXE` in C:\Program Files\Accessories, are the
  same program with WordPad's window and an RTF reader; the boot makes
  that folder on C: (`boot.rs`).
  From Windows 98 on, `IEXPLORE.EXE` in C:\Program Files\Internet
  Explorer has Windows 98 SE's version resource and ends at once
  (`iexplore.rs`), for setups that find the browser through its App
  Paths key; the boot makes the folder and its PLUGINS folder.
  `WINHELP.EXE` and `WINHLP32.EXE` are the same message loop around
  WinHelpMain (`user32/winhelp/program.rs`), which opens the help file
  the command line names in WinHelpA's viewer; closing the viewer ends
  the program.
- The CD-ROM drive takes SCSI commands through WNASPI32.DLL, ASPI for
  Win32, as Windows 98 SE's does (`wnaspi32.rs`). Copy protections read
  their discs that way: SafeDisc 2 loads it to check the CD. On Windows
  98 the DLL hands each request block to APIX.VXD, and the IOS and the
  IDE port driver send it to the drive as an ATAPI packet. Here the
  drive is the ATAPI drive a booted Windows finds on the IDE channel
  (`ide::Atapi`), of its own, since the built-in Windows has no IDE
  channel: `Atapi::run_packet` runs each packet through its task file
  and data port at once, and its delays pass at once. So the disc
  answers as it does to a booted Windows 98, with the same data and the
  same sense data, MEDIUM ERROR for a sector the drive can't read.
  ASPI shows one host adapter. Its target 0 is the CD-ROM drive a booted
  system's IDE channel would show: the one it shows stays while it has a
  disc, and it moves to a disc in another CD-ROM drive only when its own
  is empty (1 when MOUNT's `-ide` puts it on a slave). SC_EXEC_SCSI_CMD
  and SC_RESET_DEV run on the drive at once. Without an event,
  SendASPI32Command returns SS_PENDING with the final status already in
  the block and the posting routine called, as when APIX's thread runs a
  command at once. With an event, it returns SS_PENDING with the block
  still empty, and the scheduler finishes the block and sets the event
  afterwards, as APIX's thread does. The registry has the drive's device
  keys (HKLM\Enum and Config Manager's nodes in HKEY_DYN_DATA), which
  SafeDisc 2 reads to find the drive letter of an ASPI target.

## Video

All output goes through the emulated video hardware (`screen.rs`):

- **GDI and windows**: one desktop in a mode of the display adapter: 800x600
  at 32 bits a pixel on a VESA card, and at 16 on a Banshee or Voodoo3,
  which use the card's own modes, set through its registers as 3dfx's driver
  set them. Windows are drawn into it. The raster fonts are drawn from the
  VGA's ROM glyphs, scaled, with the dialog faces' character widths taken
  from Windows 98's own raster fonts (`gdi32/font.rs`). MS Sans Serif's
  8-point size, the font of menus, dialogs and buttons, is too narrow for a
  squeezed ROM glyph to stay legible, and has glyphs drawn for it with
  one-pixel strokes (`gdi32/sans8.rs`): the printable ASCII characters, code
  page 1252's other letters and its Spanish and French punctuation, the
  Central European and Baltic letters with a stroke, and the Latin letters
  with accents built from them. Greek and Cyrillic letters there take the
  glyph of the Latin letter they look like, five have one of their own, and
  the others are drawn from outlines as in the larger sizes. The raster
  fonts of code pages 1250, 1251, 1253, 1254 and 1257 have the sizes,
  metrics and widths of Windows 98 SE's own (`gdi32/raster_charsets.rs`,
  `fixtures/probe-raster-charsets`). MS Sans Serif's sizes over 8 points are
  drawn from the outlines of the bundled Liberation Sans, one bit a pixel,
  with columns beside the stems dropped or doubled where Windows' width
  differs (`gdi32/sans.rs`), and MS Serif's in the same way from Liberation
  Serif. MS Serif's sizes up to 8 points and Small Fonts at 5 to 7 have
  glyphs drawn for them (`gdi32/small.rs`); which size a height gets and the
  widths are Windows' (`fixtures/probe-raster-widths`). The System font's
  16-pixel size, VGASYS.FON's, is drawn with the glyphs of Wine's System
  font (`gdi32/system16.rs`, from `tools/gen_system_glyphs.py`), which has
  VGASYS.FON's widths. The characters code page 437 lacks (Central European,
  Cyrillic, Greek, Turkish and Baltic letters) are drawn from FreeDOS's
  CPIDOS fonts in the same three sizes, which `tools/gen_cpi_glyphs.py`
  extracts into `video/assets/CPIDOS_glyphs.bin`. A font's bytes are those
  of its character set's code page; the raster faces have the system
  locale's character set, Arial, Times New Roman and Courier New the six of
  WGL4, and the font mapper weighs the character set over the face as
  Windows does. Arial, Times New Roman and Courier New move on by Windows
  98's widths (`gdi32/truetype.bin`, which `tools/truetype_metrics.py` makes
  from `gdi32/truetype.txt`) and are drawn from the outlines of Windows' own
  font files where the machine has them (the `windows_fonts` setting,
  `gdi32/outlines.rs`), else of the Liberation fonts, which have the same
  advances (`gdi32/liberation/`). An outline is hinted and filled as
  Windows 98's rasterizer does it, with the dropout control for thin strokes
  that the font's programs ask for (`gdi32/scan.rs`,
  `gdi32/scan_control.rs`, `fixtures/probe-truetype-dropout`).
  `AddFontResourceA` reads the FNT resources of a program's .FON file, or a
  bare .FNT (`gdi32/fnt.rs`): their faces are listed with the built-in ones,
  a font that names one is drawn with its glyphs at the nearest size, and a
  save state keeps their bytes. With `windows_color_depth=8` the desktop has
  8 bits a pixel, and GDI keeps a system palette in the DAC as Windows does
  on a 256-colour display: palettes realized in the foreground or the
  background, `PC_RESERVED` entries for `AnimatePalette`,
  `SetSystemPaletteUse`, and `WM_PALETTECHANGED` and `WM_QUERYNEWPALETTE`
  for the windows (`gdi32/palette.rs`).
- **When the desktop is there**: Windows has it from its start. Here a
  session starts on the DOS screen, and setting the desktop's mode clears
  that text and the video memory. The first window that shows brings the
  desktop up, and so do drawing on the screen and a DirectDraw surface in
  video memory or of the screen (`ddraw/display.rs`, `ensure_mode`). A
  program for the GUI subsystem that does none of these gets it after one
  second (`win32::show_desktop_for`), so that a tool that ends by then
  leaves the prompt's text. It waits while the program, or one started
  after it, shows a console, which is the DOS screen, or while a DOS
  program runs, and for a second after that, so that a tool's text stays
  when the program that ran it ends. A desktop without a window on it
  also goes when a program gets a console. A console whose program was
  started with SW_HIDE doesn't count for any of this. Otherwise it goes
  when the last window and the last such program have gone. It stays
  while a program has a surface in video memory, which a mode set would
  clear.
- **DirectDraw** (`ddraw/`) in exclusive full-screen mode sets the mode
  the game asks for. Surfaces in video memory are in the card's memory,
  which each process that uses DirectDraw has mapped whole, so `Lock`
  returns a pointer into it and the game's own pixel loops write
  straight to the card; surfaces in system memory are in the process's
  pages. `Flip` moves the display start, and palettes go to the DAC. In
  a window the primary surface is the desktop. A Voodoo Graphics or
  Voodoo2 add-on card is a second DirectDraw device (`ddraw/voodoo.rs`),
  as 3dfx's DirectX drivers made it, whose primary surface, back buffer
  and Z buffer are the card's buffers.
- **Glide 2.x** (`glide2x.dll`, `glide/`) is written in Rust against the
  emulated Voodoo's registers, as 3dfx's library was against the card.
  The Voodoo emulation (`src/voodoo/`) does the rendering, and 3dfx's
  MiniGL drivers, which games of the time shipped, run on top of it.
  `grSstControl` moves the monitor between the card and the 2D picture
  while the display stays open, as a game with DirectDraw menus and
  Glide races does between the two: a Voodoo Graphics or Voodoo2 turns
  its pass-through, and a Banshee or Voodoo3 gives the display back and
  later takes it again, with the textures where they were. **Glide 3**
  (`glide3x.dll`), which 3dfx's OpenGL drivers for the Voodoo2, Banshee
  and Voodoo3 use, is the same code with Glide 3's functions: vertices
  in the program's own layout, in arrays, strips and fans and in clip
  coordinates, log2 texture sizes, and `grGet` and `grQueryResolutions`
  in place of `grSstQueryHardware`.
- **Direct3D** (IDirect3D to IDirect3D7, `ddraw/d3d/`) has one device, the
  card's HAL, as 3dfx's Direct3D driver was: on a Banshee or Voodoo3 as the
  display adapter, so DirectDraw, GDI and Direct3D share one frame buffer
  and Direct3D in a window works, and on a Voodoo Graphics or Voodoo2 add-on
  card in full screen. Transform, lighting, clipping and fog are done on the
  processor (`pipeline.rs`), as Windows' Direct3D did them for the card, and
  the HAL draws the screen vertices through the Glide layer's triangle setup
  (`hal/voodoo.rs`). Direct3D has no rasterizer of its own: it would be a
  second 3D pipeline to keep correct, and the Voodoo emulation already
  replays its triangles in OpenGL. The card's limits (16-bit colour and
  depth, 256x256 textures) are the ones games of the time were written for.
  On a ToadForce (`docs/toadforce.md`) as the display adapter the same
  device draws through that card's HAL (`hal/toadforce.rs`), which sends the
  card its level 1 commands: 32-bit targets, 24-bit depth with stencil,
  textures up to 2048 pixels a side, compressed and bump formats.
  `hal/mod.rs` is the interface both are behind. D3D8.DLL (`d3d8/`) is
  DirectX 8.1's Direct3D on a Banshee or Voodoo3, and OPENGL32.DLL
  (`opengl32/`) is OpenGL 1.1 there, on a ToadForce, and on a Voodoo2
  in full screen.

Painting follows Windows 98 SE's messages, compared by probes there.
The differences that remain are listed in
[builtin-windows.md](builtin-windows.md#painting). What a change on the
screen uncovers (`invalidate_screen` in `user32/paint.rs`) stays cropped
to the window's shape, so a window gets no WM_PAINT or WM_NCPAINT for
what its region cuts off. No probe has compared that crop with Windows.

### DXT surfaces

The card has no compressed textures, so DXT1 to DXT5 surfaces are in
system memory, as DirectX 7 makes them on Windows 98 SE with a card
without them. A program decodes them into a 16-bit texture with `Blt`
or `BltFast`, as The Operative: No One Lives Forever does. A probe
program run on Windows 98 SE with DirectX 7.0a, and on Windows 11, gave
what `ddraw/dxt_blt.rs` and `video/dxt.rs` do:

- A DXT surface's width and height are multiples of 4, or creating it
  fails with DDERR_INVALIDPARAMS. Mipmap levels below 4 pixels are one
  block each, and `Lock` gives the size of the level as its pitch.
- The decoder follows S3TC, with DirectDraw's differences: DXT5's alpha
  values between the two ends run from the second to the first, DXT2
  to DXT5 have three colours and black when the first colour isn't
  greater, as DXT1 does, and DXT2's and DXT4's colours are clamped to
  their alpha.
- A blit to a 16, 24 or 32-bit RGB surface keeps the top bits of each
  channel, and a 32-bit destination gets the alpha in its top byte
  even without alpha bits. A stretch takes the source pixel at the
  middle of each destination pixel, in 16.16 fixed point.
- A blit to an 8-bit palette surface succeeds and draws nothing, a fill
  of a DXT surface fails with E_NOTIMPL, and so do a source colour key
  and DXT2 or DXT4 to a format with alpha.
- Windows compresses what is blitted to a DXT surface. Blocks of the
  same format between rectangles on block boundaries are copied as they
  are; anything else (an RGB source, another DXT format, a stretch, a
  mirror, a rectangle within blocks) is compressed by `video::dxt`'s
  encoder, which picks the end colours that decode nearest the pixels
  and isn't Microsoft's block for block. The blocks the rectangle cuts
  are decoded, given the new pixels and compressed again. DXT1 keeps a
  pixel of alpha under 128 transparent. DXT2 and DXT4 take colours
  multiplied by their alpha from a source that isn't premultiplied, and
  a premultiplied source goes only to them. What Windows does with the
  premultiplied formats here wasn't probed. Rage Rally loads its
  textures this way, from A8R8G8B8 into DXT2 and DXT3, mirrored up and
  down.

## Movies

AVIFIL32.DLL reads AVI files, and MSVFW32.DLL's DrawDib functions decompress
and draw their frames (`vfw/`). AVIStreamGetFrame decompresses a video
stream's frames to a DIB of the program's choice, 24 bits a pixel by
default, from the last key frame on. The codecs are Indeo Video 3 and 5,
decoded by the `oxideav-indeo` crate, Indeo Video Interactive 4, Cinepak and
Video 1. Indeo 3's pictures match FFmpeg's, but in one of A Fork in the
Tale's films, which restarts its frame numbers: FFmpeg's go wrong there from
the fifth frame on. Indeo 5's match in films with one luma band and no
transparency, key frames and the frames that depend on them, but for one
frame of Call to Power's `GW00A.avi`. A frame that both decoders refuse as
damaged leaves the picture before. In films with four luma bands or with
transparency, such as most of Rent-A-Hero's, the pictures differ from
FFmpeg's. For Rent-A-Hero's, the crate's README says that its planes are
IR50_32.DLL's, but for a few pixels that the driver doesn't set. A
transparent pixel takes the stream's transparency colour, or black without
one, as the driver writes it, in 8 bits the nearest index, and keeps the
picture's own values in the YUV formats of DirectShow
(`fixtures/probe-indeo5-transparent`): Rent-A-Hero keys that colour out.
An Indeo 4 film with bidirectional frames holds each inter frame ahead of
the frames that are shown before it: the decoder shows it one inter frame
later, as Intel's codec does (`fixtures/probe-indeo4-frame-order`).
Cinepak's pictures match FFmpeg's exactly, every tenth frame of Wages of
War's two Cinepak movies. ICInfo lists them as installed `vidc` codecs,
under the drivers that Windows 98 SE's SYSTEM.INI names. It lists Indeo 4
too, which 98 SE's doesn't: a program that asks whether it is there before
it plays a movie, as Age of Empires does, finds it. The registry has the
same keys for them as 98 SE (`MediaResources\icm`), and none for Indeo 4.
ICOpen opens them to decompress, and ICClose closes the handle; a mode that
compresses or draws finds no codec. Rent-A-Hero opens Indeo 5 before it
starts, to see that it is there.

A codec that a program's own setup installs, a DLL that SYSTEM.INI's
`[drivers32]` names as `VIDC.<FourCC>`, opens with ICOpen and ICLocate
too (`vfw/driver.rs`), after the built-in ones. It runs as the program's
code: its DriverProc gets the messages that Windows 98 SE's MSVFW32 sends
(`fixtures/probe-vfw-installed-codec`). Mayday: Conflict Earth starts its
campaign only with the one it installs. MCI's AVIVideo device plays films
with such a codec as well (`winmm/mci/film.rs`): the process's multimedia
thread calls it for each frame. AVIStreamGetFrame, DrawDib and the
ICSeqCompress functions use the built-in codecs only.

## Sound and input

- **DirectSound and `waveOut`**: buffers stay in guest memory; a device
  reads them at the emulated rate and mixes them into the host's sound,
  through the host mixer like the Sound Blaster. Play cursors and
  notifications come from emulated time (`dsound/`, `winmm/`).
- **`midiOut` and MCI**: MIDI goes to the MPU-401's synthesizers
  (FluidSynth, MT-32, SC-55); MCI CD audio to the CD audio player.
- **DirectMusic** (DirectX 6.1, `dmusic/`): DMUSIC, DMIME, DMLOADER,
  DMSTYLE, DMBAND and DMCOMPOS, their classes made through OLE32. The
  performance and the segment also answer to DirectX 7's other IDs of
  their interfaces (`IID_IDirectMusicPerformance2`,
  `IID_IDirectMusicSegment2`). The loader reads segments (.sgt), MIDI
  files, DLS collections, bands, styles and chord maps from files, memory
  or OLE32's streams on global memory and caches them. The objects load
  themselves (IPersistStream::Load) and describe what they would load
  (ParseDescriptor) from any stream, a program's own IStream through its
  Read. A performance plays segments' sequence, tempo, time signature,
  system exclusive and band tracks by the emulated clock on the process's
  multimedia thread, with notifications. A style track's style plays
  over the chord and command tracks (`dmusic/style.rs`): each measure
  takes the pattern of the groove level, each part a variation that fits
  the chord, and the music values become notes of the chord and its
  scale. The style is found through the loader that loaded the segment,
  or the IDirectMusicGetLoader of the program's stream it was loaded
  from. A style's motif (GetMotif) is a segment that plays its pattern
  over the chord of the primary segment. Both ports it lists (the
  Microsoft Synthesizer and the MIDI mapper) are the MPU-401's
  synthesizer, which plays downloaded DLS instruments by their General
  MIDI patches. The composer isn't there.
- **Input**: from the emulated 8042 keyboard, the PS/2 mouse and the
  game port, so the frontends, the debug server's input injection and
  key remapping need no changes. DirectInput (`dinput/`) and window
  messages both read from them.

## Network play

DirectPlay (`dplayx/`) has IDirectPlay of DirectX 3 to IDirectPlay4A,
with the IPX and TCP/IP service providers. Both carry the session over
the instance's LAN room: DirectPlay's packets are IPX packets on a socket
of the built-in DOS's IPX driver, which the switch and the relay pass on
as they do a DOS game's. The host of a session answers the enumeration
requests every endpoint broadcasts, so every member of a room sees every
session hosted in it, and takes in the members, who then talk to each
other directly. Messages that must arrive (guaranteed ones, and every
change to the session) go over a link that sends them again until they
are acknowledged, in order; a member silent for 20 seconds is taken for
gone. The protocol is rust-dos's own. What the program sees follows
Windows 98 as Wine's DirectPlay tests recorded it: which players get
which system messages, in which order, and the sizes of the messages.
DPLAY.DLL, DirectX 3's, which some games import by ordinal, makes and
lists DPLAYX's objects and providers, as Wine's does. WS2_32 and WSOCK32
share a virtual UDP network. Their stream handles live in a separate
table with the owner and notification request, outside UDP delivery.
They have no TCP transport.

DirectPlay 8 (`dpnet/`, DPNET.DLL) has the peer, the client, the server,
the lobbied application and the address of DirectX 8, on a machine whose
service providers can't start (#1248). The
four providers DirectX 8.1 registers are listed only when a program asks
for every registered one, and hosting, joining and looking for a session
fail on the device address. The client and the server share the peer's
methods where theirs do the same. The lobbied application registers
programs under `HKLM\Software\Microsoft\DirectPlay8\Applications`. It
has no sessions over the LAN room yet. DirectX 8.x keeps the address in
DPNADDR.DLL and the lobby classes in DPNLOBBY.DLL; the built-in Windows
has them all in DPNET.DLL, as DirectX 9 does, and has no lobby client
or IDirectPlay8AddressIP yet (#1251).

## Setup programs

A game on CD is installed in one of three ways, which the player page
lists: its setup runs under the built-in Windows, its installer's
archives are unpacked in Rust, or an installed copy is used with its
registry keys from the profile's `.reg` file.

### InstallShield's launcher

InstallShield's 16-bit `SETUP.EXE` (InstallShield 5, and InstallShield 3
releases that ship the 32-bit engine) only unpacks its engine and starts
it. An NE program with `_INST32I.EX_` beside it is taken for that
launcher (`launcher.rs`) when its module name is `ISSET_SE` and it holds
the archive's name, as all the launchers checked for #2433 do, whatever
their file is called. Any other Windows 3.1 program there, such as a
publisher's own setup program, runs as a Win16 task. So does a launcher
that a Windows 3.1 program starts (with WinExec, LoadModule or INT 21h
AH=4Bh).

An NE file that is for OS/2, or that the `crates/ne` parser can't read,
is never taken for the launcher. It counts as a DOS program, so its DOS
stub runs, in a DOS machine (`dosvm.rs`) when a Windows program starts
it. A RunOnce command that names one doesn't start. Real-mode code that a
Windows program called can't start a Windows program: the launcher's stub
runs there too, and nothing is unpacked.

In place of a launcher that DOS, a Win32 program or a RunOnce command
starts, the files of the archive (a list of PKWARE DCL members, read by
the installshield crate's `EngineArchive`) go to `TEMP`, all but the
16-bit `BOOT16.EXE`, and the engine starts with the command line Windows
98 SE's launcher gives it, as a probe program read it from the running
engine there:

```
C:\WINDOWS\TEMP\_INS0432._MP -fD:\SETUP.INS  -z1 -cx -xC:\WINDOWS\TEMP\
```

That is launcher 5.00.149's. Later ones (5.00.212 and 5.00.221) add the
setup's folder and its language, the `Default=` of `SETUP.LID`'s
`[Languages]`; one of them gave this, found in the memory of Windows 98
SE running it:

```
-fD:\SETUP.INS  -z1 -cx -xC:\WINDOWS\TEMP\ -x1D:\ -q10009
```

Their engine looks for the setup's `layout.bin` and cabinets in the
folder `-x1` names, or without it in `TEMP`, and ends at once when they
aren't there. Which arguments a launcher gives is in its table of them,
strings ending in a zero, so the built-in Windows gives `-x1` and `-q1`
when that table has them. The launcher's `_ISDEL.EXE`, which deletes
those files after setup, is 16-bit and isn't run, so they stay in
`TEMP`.

### What setups need

These behaviours exist for setup engines, each as Windows 98 SE does it,
checked with a probe program there:

- A write to a module's resources, which are read-only pages, succeeds:
  Windows 98 makes the page writable and the write goes through, though
  VirtualQuery says read-only and IsBadWritePtr says the page can't be
  written (InstallShield's engine draws into its own bitmap resource).
- WINSPOOL.DRV with EnumPortsA (FILE:, LPT1:, COM1:, COM2:).
- ADVAPI32's security descriptor functions return TRUE with error 120
  (InitializeSecurityDescriptor, SetSecurityDescriptorDacl and
  SetSecurityDescriptorOwner) or FALSE with it (InitializeAcl,
  AllocateAndInitializeSid and the token functions). InstallShield's
  engine writes no registry key when InitializeSecurityDescriptor fails.
- MPR.DLL with WNetGetConnectionA, which finds no drive redirected,
  and WNetGetUserA, which returns the local logon name when called
  without a resource name.
- The temporary folders and Program Files are there when the session
  starts: the boot makes the folders TEMP and TMP name,
  `C:\WINDOWS\TEMP`, and the folders the registry's ProgramFilesDir and
  CommonFilesDir name (`C:\Program Files` and its `Common Files`), as
  Windows has them from its install on and a game's C: drive starts
  without them. GetTempPathA makes its folder again when it isn't there.
- GDI32 keeps metafiles (SetMetaFileBitsEx) and plays them
  (PlayMetaFile): Wise's dialogs draw their pictures from them. It
  plays enhanced metafiles too (`gdi32/emf.rs`: GetEnhMetaFileA,
  SetEnhMetaFileBits, PlayEnhMetaFile), as Windows 98 SE does
  (`fixtures/probe-enh-metafile`): Skipper & Skito: 1,2,3 prints its
  worksheets from them. It doesn't record those yet, and CreateEnhMetaFileA
  fails (#4197); Visual Basic 5, which asks for one as a window with a
  UserControl closes, goes on without. It does record metafiles
  (`gdi32/record.rs`: a CreateMetaFile DC, whose drawing calls each add
  their record) and makes an enhanced metafile of one (`gdi32/convert.rs`:
  SetWinMetaFileBits), as Windows 98 SE does
  (`fixtures/probe-metafile-record`).

What an install by these setups differs in from one on Windows 98 is in
[builtin-windows.md](builtin-windows.md#how-an-install-differs).

### Unpacking in Rust

`crates/installshield` (`rust-dos-installshield`, pure Rust without
unsafe code, deflate from flate2) reads installer archives without
running the setup. Its readers follow those of the refurbished-dinosaurs
toolkit (`RefurbishedDinosaurs.LegacyFormats`, MIT), which are C#, so
they are ported rather than reused:

- InstallShield 5 and 6 cabinets (`data1.hdr` and `dataN.cab`, major
  versions 0, 5 and 6), laid out as Unshield reads them. Compressed
  members are deflate chunks with 16-bit lengths or, in some version 0
  sets, raw deflate ending each chunk with `00 00 FF FF` (Unshield's
  `-O`). Nothing in the header tells the two apart, so the profile names
  the form and the reader never guesses it. Version 6 members are
  checked against the header's MD5, the others by size. A major version
  7 header is refused.
- InstallShield 3 archives (`_SETUP.1`, `.Z` files inside
  self-extractors), whose members are compressed with PKWARE's DCL
  implode, decoded as zlib's `contrib/blast` describes the format.
- The header is checked whole before any member is read: relative paths,
  data inside the volumes, and limits on counts and sizes. Entries the
  reader can't read (marked invalid, stored outside the cabinet, two
  different files at one path) are listed with the reason, and the rest
  of the set still opens; a file at a shared path is read by its index.
- A cabinet places files by file group. The reader reports each member's
  groups, and the profile maps groups to folders under the install
  folder, recorded from a real install as its registry keys are.

`rust-dos unpack` (`src/unpack.rs`) lists or extracts a set or an archive
on the host, by file group if asked, and a game profile's `[install]`
section unpacks one from the game's drives onto them the first time the
game starts (`src/install.rs`), with the profile's `windows=builtin` and
`games/<id>.reg` doing the rest of what setup would.

## Windows 3.1 programs

Win16 programs (NE files) run as Windows 95 runs them (`src/win16/`).
Their tasks are threads of one Win32 process, the Win16 process
(KRNL386.EXE), which they share: its address space, its LDT, where their
segments' selectors are, and the global heap. The system's 16-bit
modules (KERNEL, USER, GDI and the others) are NE images the emulator
builds, each export a stub that traps into Rust, and most of them go on
to the 32-bit function that does the work (`thunk.rs`). Tasks take turns
as Windows 3.1's do, while the Win32 processes' threads go on around
them.

Behaviours of Windows 3.1 and Win32s that Windows 98 lacks come from
compatibility shims, which
[compatibility-shims.md](compatibility-shims.md) lists.

Selectors come from the LDT from entry 80h on (`ldt.rs`); the entries
below it are the flat selectors and the threads' TIB selectors. The
emulator's Windows boots the same way every time, so two instances give
a program the same selectors, which two real PCs almost never do: their
drivers and the programs run before differ. A program can tell the two
ends of a link apart by them. Metal Marines answers the other side's
CONNECT with a far pointer of its own and takes an answer whose pointer
equals its own for its own message coming back, so two instances never
connected (#661). A machine linked to another therefore keeps some
entries from 80h on out of use when its Win16 process is made, and
everything after comes that many entries later:

- In a LAN room (a null modem cable or a modem to the other player, IPX
  or a network card through the room), its member index, 1 to 200,
  which the relay gives no two members at once.
- Linked but not in a room yet (a null modem cable or room in the
  settings, a modem that takes calls on `modemlisten`, a LAN command
  run before the room answered): 256 to 319 entries, from a hash of the
  `[network]` and `modemlisten` settings mixed with random bytes. Two
  ends that share one configuration file then differ in 63 of 64 starts;
  in a deterministic run the random bytes come from the start time, and
  the settings keep two ends set differently apart.
- No link: none, so single machines, save states, the determinism tests
  and the game suite's shots lay out as before.

The reserved entries stay empty descriptors that no fixed selector
uses. They are in the LDT's map of entries given out, which a save
state keeps, so a restored machine has the layout it was saved with.

### Level 0 code in Windows 3.1 programs

Some Windows 3.1 programs run code of their own at level 0, through
descriptors and call gates they write in the LDT, and expect enhanced mode's
VMM around them. The built-in Windows is Windows 98's for every program, so
they get Windows 3.1's VMM only from the shim `Win31Vmm` (`shims/win31.rs`),
as a game fix or the `windows_shims` setting gives it. A task that starts
with it gives the Win16 process what Windows for Workgroups 3.11 shows such
programs, measured there with probes (`tests/win16/data/win31-vmm/`), until
the process ends, as it is the machine's there (`task::win31_vmm`). Where
VMM can't be given (a process restored from an older state, or too little
memory), a task a game fix gives it to doesn't start, and one that has it
from the setting alone starts without it (`task::bring_win31_vmm`):

- The LDT's alias, a level 3 data selector whose segment is the LDT, at
  00F7h (`ldt::LDT_ALIAS`). Descriptors written through it take effect at
  once, call gates included. Windows 3.1 gives it through INT 2Fh AX=168Ah's
  "MS-DOS" extensions (function 0100h), and its number isn't fixed (00DFh on
  86Box, 00A7h on qemu); 00F7h is an entry nothing else uses here, and
  168Ah's entry gives it as Windows 3.1's does (`dos::ms_dos_extensions`).
- VMM's place at the start of the shared arena: zeroed pages from 80001000h
  on, and the process's own page directory mapped at 80038000h, where
  Windows for Workgroups 3.11 on 86Box maps its own among its pages
  (`loader::commit_win31_vmm`). All are writable and open to level 3, as
  there. That brings a known problem: a directory entry a task writes maps
  what it says, so a page mapped twice, or one of another process, can go
  back to the pool twice, or go out to the page file while another entry
  still maps it (#3489). VMM's code isn't the built-in Windows', so the
  pages hold zeros where Windows 3.1 has VMM's data. The place itself,
  address space alone, is kept free in every Win16 process
  (`loader::reserve_win31_vmm`), since the program with the shim may start
  after others.
- One set of debug registers for all tasks. On Windows for
  Workgroups 3.11, what one task's level 0 code puts in DR1 (the one
  probed) is what the other tasks read: one started after it, and one
  started before that yields. Each task here is a thread, which has
  its own, so a task that stops running, ends or has its registers set
  passes them on to the others, and a new task starts with them
  (`task::share_debug_registers`). The tasks that run a Win32
  program's 16-bit calls are tasks too and share them; the Win32
  threads keep their own.

### What Windows 3.1's calls cost

The built-in Windows charges Win16 programs Windows 98 SE's measured
time for GDI's uploads and blits and for KERNEL's resource functions.
Two shims of the `win31` set give a task Windows 3.1's instead:
`Win31DibCosts` for SetDIBits, CreateDIBitmap with CBM_INIT,
SetDIBitsToDevice and StretchDIBits into the display's format
(`src/win32/shims/win31/dib_costs.rs`), and `Win31ResourceCosts` for
FindResource, SizeofResource, LoadResource and LockResource
(`src/win16/resource.rs`). The same probes ran on Windows for
Workgroups 3.11 with S3's Windows 3.1 driver, on the 486DX2-66 board
and Trio64 of the Windows 98 SE results, at 640x480 and 8 bits a pixel
(`fixtures/probe-gdi-upload/`, `fixtures/probe-gdi-blit/`,
`fixtures/probe-win16-resource-time/` and `fixtures/probe-win16-ticks/`,
each README's "Windows for Workgroups 3.11"); the upload and resource
probes also at 16 and 32 bits a pixel, and on a Pentium II 350 with the
same card. The resource shim gives the families after the 486 the
Pentium II's costs; the DIB shim gives each family the costs of the
machine whose Windows 98 SE time for the call is nearer its own, in the
ratio of the two. Against Windows 98 SE on the 486:

- SetDIBits of a DIB with 256 colours spends about 7.4 ms a call before the
  first pixel: each colour of the table is matched to the palette selected
  in the DC, realized or not, about 29 us a colour, on every call. S3's
  driver handles DIBs itself (RC_DI_BITMAP, RC_DIBTODEV and RC_STRETCHDIB),
  so these are its costs and GDI's together. A SetDIBits of 1x1 took 7.47
  ms, where Windows 98 SE's took 0.25 ms; RLE8 bits of 416x158 took 26.25 ms
  against 3.59 ms, uncompressed 8-bit bits 4.4 times as long, and 24- and
  32-bit bits a second a call. A palette of the table's colours in the DC
  made a SetDIBits through it take 63.9 ms, or 107 ms with a palette unlike
  the table, where Windows 98 SE took 6.84 ms either way. At 16 and 32 bits
  a pixel there is no palette to match: the 416x158 frame took 23.75 and
  24.75 ms whatever the DC held.
- BitBlt and PatBlt cost the same within 10 us a call and 0.1 to 0.4 us a
  line; a 416x158 frame to the window took 2.93 ms against 2.89 ms.
  StretchBlt to twice the size took 6.3 times as long (29.3 ms against
  4.68 ms, 208x79 to 416x158). SRCINVERT and a copy from a monochrome
  bitmap took a seventeenth and an eighth of Windows 98's time, but 86Box
  doesn't time the S3 engine, so these two aren't a real card's.
- The fixed costs of FindResource, SizeofResource, LoadResource of a
  resource in memory and LockResource were less than half of Windows 98's;
  each entry FindResource passes cost the same (0.28 us by number, 3.7 us by
  name). Loading a non-discardable resource of 8,100 bytes or more again
  after FreeResource took 7.14 ms and 65 ns a byte, each load alone in
  `RES16.EXE`'s loop (loaded in turn as an animation does, six of them took
  5.13 ms a load where alone they took 6.35), where Windows 98 SE read it
  from its cache in 0.47 ms and 58 ns a byte; one of 4,200 bytes or less
  took 0.28 to 0.54 ms. With 32-bit file access off, through SMARTDrive
  alone, the times were the same within 5%, but for LockResource's (7.9 us
  against 3.5). In `STEP16.EXE`, another module that holds a 16 KB block,
  the same resources loaded in 0.6 to 1.3 ms, and GlobalAlloc and GlobalFree
  took as long only from 128 KB. What decides the step is open (#4731).
- GetTickCount moves in steps of 54.925 ms, as `Win31Ticks` gives it.

## DOS programs

A Windows program can start a DOS program: WinExec, INT 21h AX=4B00h of a
Win16 program, CreateProcessA, ShellExecute and the C runtime's spawn
functions of an MZ file that is neither a PE file nor a Windows 3.1
program, a COM file, a batch file or a PIF (`src/win32/dosvm.rs`).
LoadModule gives 22 for one, as on Windows 98 SE. Setups do it to run a DOS
installer or a sound setup program. Windows 98 runs the program in a
virtual DOS machine of its own: the VMM gives it a copy of the first
megabyte as DOS was when Windows started, with its own vector table,
DOS data and conventional memory, and switches the processor between it
and the system's machine, so the Windows programs go on running. The
program runs full screen or in a window, as its PIF says.

The built-in Windows runs in one DOS process of the built-in DOS, whose
real mode it keeps for the real-mode code it calls (`realmode.rs`). A
DOS program starts there as that process's child. Its start is queued
by the function that starts it, which returns to its caller as on
Windows (33 from WinExec, handles of a process and a thread from
CreateProcessA). A Win16 task's program starts when the service trap
that called the function is done. A Win32 program goes on, and its DOS
program starts at the first of these:

- no Windows thread can run: they all wait, sleep or have ended, and
  none is held while a CD drive reads for it (`cd_speed`);
- a second has passed (`START_DELAY`);
- the session's last Windows program has ended. The session then ends
  once the DOS program has.

To start it, the system calls DOS's EXEC in real mode from a few bytes
in the ROM (`INT 21h`, then the trap of the return to the system),
keeping the context it goes on in afterwards in a real-mode frame of its
own kind (`Kind::Exec`).
The program runs full screen, and it and the Windows threads take turns of
100 ms and 20 ms, which give each about the share of the processor Windows
98 SE gave them (`fixtures/probe-dos-child-suspended`, `dosturn.c`). At the
end of the DOS program's turn, between two of its own instructions (not in
the BIOS's code, a hardware interrupt's handler or a CD drive's wait), the
system keeps its processor, mode included, the real-mode frames above its
EXEC and its instance data, gives the Windows programs theirs and goes on
from the EXEC frame's context as after an interrupt. At the end of their
turn, or when none of their threads can run, the running thread's context or
the idle loop's goes in the EXEC frame and the DOS program goes on. The DOS
program keeps the screen in their turns: the desktop waits for its end,
DirectDraw's and Glide's mode sets fail, GDI draws into the desktop's video
memory, which text and VGA modes leave alone, or into a copy of it while the
program shows a VESA mode. When the program ends, DOS goes back after the
INT 21h, the trap returns to the system, and the process and thread objects
get its exit code and are signaled. What Windows 98 keeps apart for each DOS
machine is put back as it was before the program started: the vector table,
DOS's current drive and directories, its memory strategy and upper memory
link, the PICs' masks, the timer's rate, the mouse driver's event handler,
and the FPU and SSE registers of the thread that ran. The desktop is painted
again, or the mode DirectDraw or Glide set is set again, with DirectDraw's
surfaces lost, and the Windows programs go on. A Win32 program that waits
for the one it started (WaitForSingleObject, GetExitCodeProcess, a loop
looking for a file the program writes) first finds it running and then
ended. A Win16 task (GetModuleUsage of WinExec's 33) finds it ended,
unless it started a Windows program, from which on the task takes turns
with it. The files it wrote are on the same drives.

Before EXEC, the DOS process's memory block is cut down to what it uses
(its PSP, its DOS stub and its stack), so the program gets the rest of
conventional memory, and EXEC's parameter block, the command tail, the
path and the environment go in a block of their own. The environment is
the system's, the first program's (`dosvm::system_environment`), whatever
the caller has or gives CreateProcessA, as a new DOS box has it on
Windows 98 SE (`fixtures/probe-dos-starts-windows`). A console program's
DOS program runs in its console and gets the environment that
CreateProcessA gives, but not with ShellExecute, `_P_DETACH`,
CREATE_NEW_CONSOLE or DETACHED_PROCESS, which make a new DOS box.

The files and pipes that STARTF_USESTDHANDLES names, or that the caller has
as its own standard handles, are the DOS program's handles 0 to 2, and so
those of a batch file's commands and programs
(`src/win32/dosvm/standard.rs`). A program in a new DOS box
(CREATE_NEW_CONSOLE, DETACHED_PROCESS, ShellExecute, START) doesn't get the
caller's own. A pipe is a device in DOS's file table (`CharDevice::Pipe`),
and a DOS program that reads one waits until something comes or no writer is
left. DOS's console input functions read the file or pipe that is handle 0.

The pages of the
Windows programs' memory pool that no program has used yet go back to the
XMS pool while the program runs, for its DPMI host and XMS memory (a DOS
extender such as DOS/4GW needs some), as Windows 98's VMM gives a DOS
machine memory from what the system has free; the pool takes them back
when the program ends. The program gets its 8.3 path, as on Windows 98. A
batch file runs in `COMMAND.COM /C`. INT 2Fh AX=1600h and 160Ah answer
from the program as in a DOS box: Windows 4.x in enhanced mode, 4.0 for
Windows 95 and 4.10 for 98.

The program starts in a folder the session keeps: CreateProcessA's
lpCurrentDirectory, or the caller's current folder when it was started.
ShellExecute changes to a shell link's working folder around its
CreateProcessA and back before the service returns, so the folder has
to be taken then. When the program ends, DOS's current drive and
folders are put back. A PIF (`src/win32/pif.rs`) starts the program it
names: its basic section gives the program (at 24h), the working
folder (65h) and the parameters (A5h), and the "WINDOWS 386 3.0"
record's parameters (at 28h in its data) take the place of the basic
ones, as Wine's winevdm reads them. Arguments on the command line take
the place of the PIF's parameters, and its working folder that of the
caller's. The program is looked for in the working folder, the PIF's
folder, and then where SearchPathA looks.

The "WINDOWS VMM 4.0" record of a PIF gives the DOS machine's DPMI
memory in KB (at 1A8h in its data; 0 is Auto, FFFFh as much as
Windows can give). On Windows 98 a DOS machine's DPMI memory is
virtual: the VMM pages it to the swap file, so a program may allocate
more than the machine has RAM, up to that limit. Redguard's launcher
starts the game through a PIF of FFFFh, and the game asks for its 3D
heap from about 45 MB on a 32 MB machine. When the PIF sets the
memory, rust-dos's DPMI host (`src/dpmi/vm.rs`) does the same: while
its clients run in protected mode, paging is on, the first megabytes
up to the machine's memory are mapped where they are, and memory
blocks go above them in a linear space of the PIF's size. A page gets
a frame from extended memory when it is first touched, and when XMS
has no more to give, the least recently used page goes to a page file
in the host's memory and comes back on a page fault. Locked pages
(INT 31h 0600h) stay in memory. Pointers the host follows itself, in
the DOS and video functions it translates and in its real-mode
callbacks, are brought in before it reads them. On Auto, and for DOS
programs not started from the built-in Windows, the host gives
extended memory as it is, without paging: Windows 98 gives an Auto
machine virtual memory too, up to a bit less than the RAM, which
rust-dos doesn't do yet.

The exit code of a batch file, and of COMMAND.COM /C, is 0 whatever its last
command gave, as on Windows 98 SE and in its DOS.

### Windows programs from a DOS program

A DOS program or batch file that a Windows program started can start
Windows programs itself (`src/win32/dosvm/children.rs`), as Windows 98 SE
has it (`fixtures/probe-dos-starts-windows`). DOS's EXEC loads the program's
DOS stub, and `win32::prepare` sends it to the trap `START` as at the prompt,
where the program is made as another process of the session, with the
environment, the command tail and the current directories of the stub's DOS
process. Its standard handles are that process's files, on the same file
table entry, so both have one file position.

- **A program with windows** goes on beside the DOS program. The stub's
  process ends with 0 after the Windows threads' next turn, so the program
  gets to run first.
- **A console program** has the DOS program wait. The stub's process, cut
  down to its PSP and a stack, stays in a loop in the ROM (`DOS_WAIT`), whose
  trap gives the Windows threads all the time until the program has ended.
  Then it ends with the low byte of the program's exit code, which EXEC's
  caller gets from AH=4Dh.

A program that can't start writes the reason on the DOS screen. Its stub's
process ends with 8 for a console program and FFh for one with windows, a
Windows 3.1 one too. A file for another processor runs its DOS stub. START
is a program of the built-in Windows (`src/win32/start.rs`,
`C:\WINDOWS\COMMAND\START.EXE`).

**Several DOS boxes** run at once, in turns (`rotate`), as on Windows 98 SE.
`State::under` has the DOS programs whose turn it isn't. They share the
first megabyte and the screen here, so one starts beside another only while
that is in a text mode, in real mode without a DPMI host or an EMS page
mapped, and leaves 256 KB of conventional memory (`fits_beside`). Else it
starts when the other has ended. The EXEC of each has a stack of its own, in
the block that holds its command tail and environment. In one DOS box one
DOS program runs at a time (`Session::dos_box`): one that the console
program of another started runs while that waits (`is_last`), and a second
one that a console program starts begins after the first has ended
(`held_back`). They go on in turns when the last Windows program has ended
(`turn_alone`).

The memory lent to DOS programs is taken back for a Windows program that one
of them starts, as far as it is still free. It is lent again after a console
program, and half of it beside a program with windows or while the DOS
program of another DOS box waits for a console program. When a DOS program
starts beside others or ends, they get it anew (`share_memory`), and a
program with windows that outlives the DOS program that started it counts as
another's (`hand_on`).

TerminateProcess of a DOS box ends its DOS program and the console program
this waits for. A DOS program that a console program started in its own box
gets the exit code at once but runs to its end, and the box goes on after
it, or ends then if it was itself terminated (`Session::ends`).

The DOS program keeps the screen beside a program with windows until it
ends, or waits for a key while that program, or one started since, shows a
window. A CHOICE with a time (/T) goes on by itself and doesn't count as
waiting. Then, or while it waits for a console program, a Windows program
that wants the desktop or a mode of its own gets the screen, and the DOS
program's text comes back when it goes on. Windows 98 SE shows both on its
desktop. A DOS program in a graphics mode keeps the screen.

### What is missing

A DOS program has the whole screen, and no window of its own on the desktop.
Two that run at once draw on one text screen. A DOS program that is in a
graphics mode, in protected mode or takes nearly all of conventional memory
runs alone, and other DOS programs wait for its end. A first megabyte and a
screen of its own for each need what the VMM keeps for each machine: a
second copy of the first megabyte, of DOS's state and of the video card's,
switched with the processor's context. The sessions that `State::under`
keeps, and the switch between them, are the place for that.

## Timing

`GetTickCount`, `timeGetTime`, `QueryPerformanceCounter` and RDTSC all
come from the emulated clock, so a game's frame pacing follows `cycles`
and is deterministic. The Windows clocks count from the system's start,
as Microsoft's references for GetTickCount and timeGetTime say, which on
a real PC is a boot's time before any program runs. Windows 98 SE gave
its first program 13.2 to 13.6 seconds on the probe machine
(fixtures/probe-boot-ticks/), and the built-in Windows' clocks start at
13.58 seconds (`idle::WINDOWS_UPTIME_MS`): GetTickCount, timeGetTime,
the times of messages, DirectShow's system clock and DirectMusic's
master clock on one count, and the performance counter 2 ms behind it.
A save state keeps that start (`idle::Uptime`). One saved by an older
rust-dos, whose clocks counted from the machine's power-on, loads with
0 and no lag of the counter, so its clocks go on from what its programs
last read. `QueryPerformanceFrequency` gives 1193180, as on Windows 98
SE, while the counter counts the PIT's 1.193182 MHz. Win16 tasks with the shim
`Win31Ticks` get GetTickCount in steps of a timer tick, and timeGetTime
and TOOLHELP's TimerCount 4.39 seconds ahead of it, as on the probe's
Windows for Workgroups 3.11 machine (fixtures/probe-win16-ticks/).
GetTickCount counts from the machine's power-on there, until a probe
shows where Windows 3.1's clocks start (#4006).

## Wine's DLLs as guest code

Wine's PE builds of DLLs at the edges of the API can run as guest code
on top of the Rust core. The core (KERNEL32, USER32, GDI32, DirectX,
WinMM) stays in Rust: Wine's versions of those sit on its NT kernel
interface and on wined3d.

The `windows_dll_folder` setting names a host folder, such as Wine's
`i386-windows`, whose DLLs a program may load (CONFIGURATION.md). The
loader (`loader.rs`) looks there for a DLL that has no built-in DLL and
isn't on the search path, and reads it as if it were in
`C:\WINDOWS\SYSTEM`; `windows_replaced_dlls` lets the folder's DLL replace
a built-in one of the same name. With the setting, `ucrtbase.dll` and
`api-ms-win-crt-*.dll` are the built-in MSVCRT, `kernelbase.dll` is
KERNEL32. The built-in NTDLL.DLL, at BFE40000h, is there with or
without the setting, as Windows 95 and 98 both have one with
`RtlUnwind` (Microsoft's D3DRM.DLL and DirectX 6.1a's ADVPACK.DLL
import it); it has `_vsnprintf` for Wine's DLLs too.

A DLL from the folder is guest code (the module flag `GUEST`). A
function it imports that no built-in DLL has gets the stub that ends a
program, but called from guest code the stub logs the name and fails the
call instead: it returns 0 with ERROR_CALL_NOT_IMPLEMENTED. For the stub
to pop a stdcall function's arguments, the loader reads their size from
the decorated names (`_Name@8`) in the folder's import libraries
(`lib<dll>.a`), which Wine installs beside its DLLs.

Wine's DLLs are built for the i686 and use CMOV, so they need
`cpu=pentium_pro` or a later processor. They inline GetProcessHeap as a
read of `fs:[30h]` and the field at 18h there. That is the process
database on Windows 95 and the PEB on Windows NT, and on both the field
is the process heap, so each TIB points at a block of the process's that
has it.

Wine 11.0's `msacm32.dll` with its IMA ADPCM codec, `imaadp32.acm`,
encodes 16-bit PCM to IMA ADPCM and decodes it back through
`acmStreamOpen` and `acmStreamConvert`, and the samples match a decoder
written from the format's definition (`tests/win32/wine_dlls.rs`, which
runs when WINE_DLLS names the folder). It takes
`windows_replaced_dlls=msacm32`, so that Wine's DLL is what runs: the
built-in MSACM32.DLL would decode IMA ADPCM with its own decoder and
hand only the encoding to the codec. MSACM32 finds the codec in
SYSTEM.INI's `[drivers32]` (`msacm.imaadpcm=imaadp32.acm`) and opens
it with OpenDriver. WINMM's installable drivers are real for that:
OpenDriver loads the DLL as LoadLibrary does, finds its alias in
SYSTEM.INI, and sends its `DriverProc` DRV_LOAD, DRV_ENABLE and
DRV_OPEN; SendDriverMessage and CloseDriver call it as Wine's `winmm`
does. ADVAPI32's `Reg*W` stubs return ERROR_CALL_NOT_IMPLEMENTED to
guest code: Windows 95's return 0 with that error set, and MSACM32
takes 0 as ERROR_SUCCESS.

Wine's `comctl32`, `comdlg32` and `quartz` don't run this way: their
window classes and dialogs are written in Unicode, so they need USER32's
and GDI32's `W` functions, which the built-in DLLs have as stubs that
fail, as Windows 95's are, and more of NTDLL and KERNEL32. The built-in
COMCTL32 and COMDLG32 are written in Rust instead, partly ported from
Wine's.

## Testing

- Unit tests per DLL area, with generated PE programs, run on both cores
  as the rest of the suite is (`RUST_DOS_CORE=dynamic`).
- Win32 games in the game suite (`docs/game-suite.md`), with golden
  screen hashes. Determinism makes the hashes stable.
- Comparisons with the same program on a booted Windows 98 SE image,
  using the debug server to compare screens and the API trace to find
  where they part.
- Wine's conformance tests (`dlls/*/tests/*.c`), in `tests/conformance/`.
  They are Win32 programs that check the API's behaviour against what
  real Windows returned. These rules apply:
  - They are kept in the repository, copied from one pinned Wine tree,
    so CI fetches nothing and they change only in a commit. Any patch
    one needs is listed in the folder's README, which also lists the
    files.
  - The tree is Wine 1.2.3. Wine tested on Windows 9x until about 2010,
    and its tests of that time accept 9x's results (`broken()`,
    `win_skip`); later trees expect NT's in places. DirectMusic's tests
    are the exception: 1.2.3 has only dmloader's `loader.c`, dmime's
    `performance.c` came in 1.4.1 and dmusic's `dmusic.c` in 1.6.2. They
    are copied from the release that first has them, and each check that
    fails is compared with the booted Windows 98 image before it is
    fixed or its result is written into `expected.txt`.
  - A test file is copied once the built-in DLL has the functions it
    calls directly, so the set grows with the DLLs.
  - They run as Windows 98 SE (`windows_version=98se`), so that the
    functions Windows 98 added are there for the tests that use them.
  - `tests/win32/conformance_tests.rs` builds them with MinGW and runs
    each under the built-in Windows: all but msvcrt's as 486 code linked
    with a small C runtime of rust-dos's own on KERNEL32, so they test
    the built-in DLLs alone; msvcrt's linked with the built-in
    MSVCRT.DLL, on a Pentium Pro. No binaries are checked in.
  - Their results (each file's summary, the places of the checks that
    fail and the tests skipped, or how a program ended early) must be
    those in `expected.txt`. Any difference, better or worse, fails the
    test, so every change to them shows in that file's diff.
  - CI runs them in a workflow of their own with Ubuntu 22.04's MinGW,
    the one the expected results were made with: on changes to the
    built-in Windows, the PE crate, the processor and recompiler, DOS's
    file writes or the tests, and every night. Without MinGW the test
    passes with a note, so `cargo test` works on any machine.
- Wine's tests ported to Windows 3.1 programs, for Win16, in
  `tests/conformance16/` (its README lists them), each cut from the
  Win32 test of the same functions in the 1.2.3 tree to what Windows 3.1
  has, and a test of the DPMI services written here.
  `tests/win16/win16_conformance_tests.rs` builds them with OpenWatcom
  and checks their results against `expected.txt` as the Win32 tests
  are checked. CI runs them in the conformance workflow with a pinned
  OpenWatcom snapshot.
- The same test programs on the booted Windows 95 and 98 images give
  the expected output where Wine's tests don't say what 9x does: a test
  passes when the built-in layer prints what Windows printed. Wine's
  1.2.3 tests accept 95's, 98's and ME's answers alike, so they show
  that the Windows 98 setting breaks nothing, but not where 98 should
  answer differently from 95. Those differences come from the booted
  images in 86Box. A run of Windows booted in rust-dos settles only
  single checks of the kinds that `docs/real-behaviour.md` ("Real
  systems booted in rust-dos") allows, each named with its kind in the
  notes that go with the run's results, and never a program's whole
  output.
- Installer archives: unit tests build InstallShield cabinets,
  InstallShield 3 archives and implode streams with a writer in the
  tests, as the PE tests build programs. A writer and a reader made from
  one reading of a format only show that the two agree, so the tests
  also decode streams that an independent decoder expanded, as the
  toolkit's tests do: the example in blast's format description, and a
  coded-literal stream pwexplode expanded to the same text. A game's own
  archive, compared entry by entry with what Unshield (or idecomp, for
  InstallShield 3) extracts, is the acceptance check. It runs outside
  the repository, as the game suite does. It covered these, all files
  equal by SHA-1 (the games are in
  [compatibility.md](compatibility.md#installer-archives)):
  - Version 5 sets with `.hdr` files (data1, _sys1, _user1), among them
    paths that hold one file per language and are read by group.
  - Version 5 sets with the header in `data1.cab`.
  - Version 0 sets, which need the marker-delimited form; the chunked
    one fails on them with a message that names the other.
  - InstallShield 3 `_SETUP.1` archives and `.Z` archives, paths equal
    too.

  No version 6 set was found on the media at hand, so version 6 is
  tested by the writer's sets alone.
- Installs: a real installer, run under the built-in Windows or unpacked
  in Rust, from media kept outside the repository as the game suite's
  are. The check is what the install leaves behind, the files written
  with their hashes and the registry keys set, compared with an install
  of the same game on the booted Windows 98 image.

## Licensing

rust-dos's own code is GPL-2.0-or-later. The programs built from it
include crates under the Apache License 2.0 alone, so as a whole they
are distributed under GPL-3.0-or-later (THIRD-PARTY-NOTICES).

- Wine's code (LGPL-2.1+) is ported, with its copyright notices kept in
  the files it went into (Direct3D, D3D8, COMCTL32, COMDLG32 and
  others); LGPL-2.1 section 3 allows a copy under GPL-2.0-or-later. The
  conformance tests are kept under the LGPL with their notices.
- The refurbished-dinosaurs toolkit's format readers (MIT) and Unshield
  (MIT) are ported into `crates/installshield`. Code from idecomp or
  pwexplode (GPL-3.0) could not be GPL-2.0-or-later as rust-dos's own
  code is, so their code is not used. The readers implement the same
  formats from descriptions of them (the toolkit's decision records,
  blast's format description), and the two tools are run as programs
  outside the repository: for research into what an archive holds, and
  to check what the readers extract.
- retrowin32's code (Apache-2.0) could not be GPL-2.0-or-later either,
  and Boxedwine's (GPL-2.0-only) can't be combined with the Apache-2.0
  crates in the programs: neither's code is used. HX DOS Extender has no
  license file, so it serves as a reference and a test, not a source.
- Nothing from Microsoft is used or shipped: no DLLs, fonts or headers
  beyond what Wine's and MinGW's public headers document.

## Rules the code follows

1. **Output goes through the emulated hardware.** No DLL draws or plays
   on the host directly, so frontends, save states and recording need
   nothing of their own for Windows programs.
2. **Direct3D runs on the emulated card's HAL**, whichever card it is
   (see "Video"), without a rasterizer of its own.
3. **No Rust frame lives across a call into the program** (see "Calling
   the program from Rust"), so a save state is possible at any
   instruction.
4. **Behaviour follows Windows 98 SE**, as probes on a booted image and
   Wine's tests recorded it, under `windows_version=98se`, and Windows 95's
   under the default.
5. **Copy protections run unchanged.** The built-in Windows provides
   what Windows 98 and the machine provide (KERNEL32's ordinal-only
   exports, VxDCall, SCSI commands through WNASPI32), and a protection
   reads the disc image as on Windows 98. A CD's protection is never
   patched, skipped or detected by name. An image that can't pass the check
   because of how it was made fails it, as on Windows 98.
6. **Installs come from the game's own installer** where it runs, and
   from unpacking its archives or an installed copy with registry keys
   from the profile where it doesn't (see "Setup programs").
7. **Wine's DLLs run only at the edges**, as guest code from a folder
   the user names, never in place of the core DLLs.
