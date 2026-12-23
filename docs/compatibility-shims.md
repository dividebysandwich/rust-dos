# Compatibility shims

The built-in Windows behaves as Windows 98 does. Some programs made for
an older Windows need a behaviour Windows 98 no longer has, and a shim
gives a program that behaviour while every other program keeps Windows
98's (`src/win32/shims/`). A program gets shims from its game fix
(`game_fixes::Kind::Shims`) or, with every program a run starts,
from the `windows_shims` setting, which names a set (`win31`, `win32s`;
[CONFIGURATION.md](../CONFIGURATION.md#emulator)).

Before you write a fix for a program made for Windows 3.1 or Win32s,
look here for a shim that already does what it needs, and give the
program that shim through its game fix's entry. Add a shim only for a
behaviour none of these has, as the module comment of
`src/win32/shims/mod.rs` says, and add its row here. A test
(`shims::tests::the_catalogue_lists_every_shim`) checks that the table
names every shim, with where it is checked, its sets and the game fixes
that have it.

Where a shim is checked decides which programs it reaches. All 16-bit
programs share one process, the Win16 process, whose shims are the
`windows_shims` setting's. A shim checked on a task (`task` below)
reaches 16-bit programs alone: a game fix gives it to its program's
task, and a Win32 program given it finds nothing of it. `Win31Vmm` is
the exception among them: a task that starts with it gives it to every
16-bit program until none of them runs. A shim checked on the process
(`process`) reaches a Win32 program from its game fix, and 16-bit
programs only through the setting. `Win31GdiHeap` is checked on both, so
it reaches both kinds of program from a game fix. The 16-bit programs
share one heap: once a task with the shim has asked for it, the other
16-bit programs' bitmaps are in it too, until none of them runs.

| Shim | What the program gets | Checked on | Sets | Game fixes |
|---|---|---|---|---|
| `GlobalFlagsWithoutLockCount` | GlobalFlags gives every block a lock count of 0, as Win32s's did; GlobalLock and GlobalUnlock still count | `process` | `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s` |
| `Win31GdiHeap` | TOOLHELP's SystemHeapInfo, and LoadModule of GDI, give GDI's heap, with each bitmap's object and device BITMAP in it as Windows 3.1's GDI kept them, and BitBlt draws from the device BITMAP, which the program may change | `process` and `task` | `win31`, `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s`, `hell-cab-win31-heap` |
| `UtRegionSelectors` | UTLinearToSelectorOffset gives an address in a region of the program's memory one of the region's own tiled selectors, as Win32s's did | `process` | `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s` |
| `Win31Version` | A Win16 task finds Windows 3.10 from KERNEL's GetVersion and INT 2Fh AX=1600h, where Windows 98 gives 3.95 and 4.0 | `task` | `win31`, `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s`, `chip-esd-win31` |
| `Win31Vmm` | Windows 3.1's VMM for programs that run their own code at level 0: the LDT's alias, VMM's pages and page directory, one set of debug registers for every task ("Level 0 code in Windows 3.1 programs" in [builtin-windows-architecture.md](builtin-windows-architecture.md)) | `task` | `win31`, `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s`, `chip-esd-win31` |
| `Win31Ticks` | A Win16 task's GetTickCount, GetCurrentTime and GetSystemMSecCount, and its messages' times, move on once a tick of the PC's timer, every 54.925 ms, where Windows 98's move every millisecond; its timers come at those ticks, and timeGetTime runs 4390 ms ahead of GetTickCount, moving every millisecond | `task` | `win31`, `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s`, `nfl-football-win31-ticks`, `vampires-coffin-win31-ticks` |
| `Win31FileDialog` | The old-style file dialog shows a Win16 task's file name in lower case and lowers it in the program's buffer, as Windows 3.1's did | `task` | `win31`, `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s` |
| `Win31DibCosts` | A Win16 task's SetDIBits, CreateDIBitmap with CBM_INIT, SetDIBitsToDevice and StretchDIBits into the display's format, and SetDIBits of uncompressed bits into a monochrome bitmap (CreateDIBitmap with CBM_INIT of black-and-white bits: the conversion to the display's format), take Windows for Workgroups 3.11's time with S3's Trio64 driver as measured, where each colour of a DIB's table is matched to the DC's palette on every call on a desktop of 256 colours (twice by StretchDIBits) and a call that draws to the window converts only the part it draws (`src/win32/shims/win31/dib_costs.rs`) | `task` | `win31`, `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s`, `nfl-football-win31-ticks` |
| `Win31ResourceCosts` | A Win16 task's FindResource, SizeofResource, LoadResource and LockResource take Windows for Workgroups 3.11's measured time; the shim charges LoadResource some 7 ms on a 486 for reading a non-discardable resource of 8,100 bytes or more again, as the probe's loop took (`src/win16/resource.rs`) | `task` | `win31`, `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s`, `nfl-football-win31-ticks` |
