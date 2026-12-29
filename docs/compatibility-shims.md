# Compatibility shims

The built-in Windows behaves as Windows 98 does. Some programs made for
an older Windows need a behaviour Windows 98 no longer has, and a shim
gives a program that behaviour while every other program keeps Windows
98's (`src/win32/shims/`). A program gets shims from its game fix
(`game_fixes::Kind::Shims`) or, with every program a run starts,
from the `windows_shims` setting, which names a set (`win31`, `win32s`;
[CONFIGURATION.md](../CONFIGURATION.md#emulator)). `FastWindowTimers` is
in no set and no older Windows had it: the setting `window_timers=fast`,
the default, does the same for every program, so the shim changes
something only with `window_timers=win98`.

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
programs only through the setting. One checked on both reaches either
from its game fix.

| Shim | What the program gets | Checked on | Sets | Game fixes |
|---|---|---|---|---|
| `GlobalFlagsWithoutLockCount` | GlobalFlags gives every block a lock count of 0, as Win32s's did; GlobalLock and GlobalUnlock still count | `process` | `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s` |
| `Win31GdiHeap` | TOOLHELP's SystemHeapInfo gives the 16-bit code of a Win32 program a segment of its own with GDI's heap, each bitmap's object and device BITMAP in it as Windows 3.1's GDI kept them, and BitBlt draws from the device BITMAP, which the program may change. Without the shim, a 16-bit program finds the bitmaps of 16-bit programs in GDI's data segment in the same way | `process` | `win31`, `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s` |
| `UtRegionSelectors` | UTLinearToSelectorOffset gives an address in a region of the program's memory one of the region's own tiled selectors, as Win32s's did | `process` | `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s` |
| `Win31Version` | A Win16 task finds Windows 3.10 from KERNEL's GetVersion and INT 2Fh AX=1600h, where Windows 98 gives 3.95 and 4.0 | `task` | `win31`, `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s`, `chip-esd-win31` |
| `Win31Vmm` | Windows 3.1's VMM for programs that run their own code at level 0: the LDT's alias, VMM's pages and page directory, one set of debug registers for every task ("Level 0 code in Windows 3.1 programs" in [builtin-windows-architecture.md](builtin-windows-architecture.md)) | `task` | `win31`, `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s`, `chip-esd-win31` |
| `Win31Ticks` | A Win16 task's GetTickCount, GetCurrentTime and GetSystemMSecCount, and its messages' times, move on once a tick of the PC's timer, every 54.925 ms, where Windows 98's move every millisecond; its window timers come at those ticks, timeGetTime runs 4390 ms ahead of GetTickCount, moving every millisecond, and a timeSetEvent timer's first call comes as a millisecond starts, as after timeBeginPeriod(1) on Windows for Workgroups 3.11, where Windows 98's comes 0.13 ms before the next one | `task` | `win31`, `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s`, `nfl-football-win31-ticks`, `bad-mojo-win31-ticks`, `vampires-coffin-win31-ticks` |
| `Win31FileDialog` | The old-style file dialog shows a Win16 task's file name in lower case and lowers it in the program's buffer, as Windows 3.1's did | `task` | `win31`, `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s` |
| `Win31DibCosts` | A Win16 task's SetDIBits, CreateDIBitmap with CBM_INIT, SetDIBitsToDevice and StretchDIBits into the display's format, and SetDIBits of uncompressed bits into a monochrome bitmap (CreateDIBitmap with CBM_INIT of black-and-white bits: the conversion to the display's format), take Windows for Workgroups 3.11's time with S3's Trio64 driver as measured, where each colour of a DIB's table is matched to the DC's palette on every call on a desktop of 256 colours (twice by StretchDIBits) and a call that draws to the window converts only the part it draws (`src/win32/shims/win31/dib_costs.rs`) | `task` | `win31`, `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s`, `nfl-football-win31-ticks` |
| `Win31ResourceCosts` | A Win16 task's FindResource, SizeofResource, LoadResource and LockResource take Windows for Workgroups 3.11's measured time; the shim charges LoadResource some 7 ms on a 486 for reading a non-discardable resource of 8,100 bytes or more again, as the probe's loop took (`src/win16/resource.rs`) | `task` | `win31`, `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s`, `nfl-football-win31-ticks` |
| `FastWindowTimers` | A window timer (SetTimer) comes when its own period has passed, 10 ms at the least, counted from when the program takes the message before, as in rust-dos 1.11, where Windows 98 SE sends it at ticks 55 ms apart; a wait in MsgWaitForMultipleObjects may see it some ms late, as there; a message that is left waiting ends no second wait, as there; of timers due together the one set first comes first, as there, where Windows 98 SE gives the one set last first; WM_MOUSEHOVER, the caret and an animation control with ACS_TIMER go by it too. A Win16 task with `Win31Ticks` keeps Windows 3.1's ticks | `process`, `task` | none | none |
| `Win31PaletteAtDestroy` | On a desktop of 256 colours, when a Win16 task destroys the foreground window, not a popup with an owner, and that window has a palette, the default palette comes in front before the next window is asked for its own, so a palette realized behind afterwards gets its colours; Windows 98 leaves the destroyed window's colours on the screen when the next window has a palette too | `task` | `win31`, `win32s` | `lunicus-win32s`, `cyberflix-demo-win32s`, `hell-cab-win31-palette` |
