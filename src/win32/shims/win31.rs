//! Windows 3.1: what its 16-bit GDI and TOOLHELP gave programs that
//! Windows 98's don't. Programs made for Windows 3.1, and the 16-bit
//! DLLs of Win32s programs ([`super::win32s`]), sometimes read GDI's
//! own data. Windows 98 SE keeps the parts they use in the same places
//! (fixtures/probe-win16-gdi-bitmap).
//!
//! From GDI.EXE and TOOLHELP.DLL of Windows 3.11 (FileVersion 3.11, on
//! its install disks):
//!
//! - TOOLHELP's SystemHeapInfo (1:11D4) checks that dwSize is 0Ch and
//!   fills hUserSegment (+08h) and hGDISegment (+0Ah) with USER's and
//!   GDI's data segments, the local heaps their objects are in.
//! - A GDI object's handle is a local handle of that heap: it is the
//!   offset of a handle table entry, whose first word is the offset of
//!   the object, the second its flags and lock count (0 for an unlocked
//!   object). GDI goes to an object through it (1:508A, `mov bx,
//!   es:[bx]`).
//! - Every object starts with a header of 0Ah bytes: the next object's
//!   handle (+00h, 0), a magic (+02h; 4F4Bh for a bitmap, checked at
//!   1:4FCF), a serial number from a count GDI keeps (+04h, a dword)
//!   and the object's metafile data (+08h, 0).
//! - CreateBitmap (1:4929) goes on to CreateBitmapIndirect's code
//!   (1:0BCB), which allocates the bitmap object at 1:0D28, 1Ch bytes,
//!   and fills it at 1:0D39: the header, then at +0Ah the global handle
//!   of a block with the device's BITMAP (GMEM_DDESHARE, 24h bytes more
//!   than the bits), +0Ch to +13h zero, +14h the handle of a block of
//!   its own for bits that don't fit in that one's 64K (0 otherwise),
//!   +16h and +18h a device's data (0 for a bitmap of GDI's), and +1Ah
//!   its flags (1: its bits cross 64K).
//! - The device's BITMAP, at 1:0C9D: bmType (+00h, 0), bmWidth (+02h),
//!   bmHeight (+04h), bmWidthBytes (+06h), bmPlanes (+08h, a byte),
//!   bmBitsPixel (+09h, a byte), bmBits (+0Ah, 16:16), bmWidthPlanes
//!   (+0Eh, a dword: bmWidthBytes times bmHeight), bmlpPDevice (+12h,
//!   0), bmSegmentIndex (+16h, __AHINCR for bits that cross 64K, else
//!   0), bmScanSegment (+18h, the rows in 64K), bmFillBytes (+1Ah, the
//!   bytes left over in 64K) and two zero words. The bits follow it at
//!   +20h.
//! - GDI locks a bitmap (1:0F95) with GlobalLock of +0Ah, and +14h when
//!   it is there, and writes bmBits with the bits' address: +20h of the
//!   block, or the bits' own block. Selecting it into a DC locks it; the
//!   display driver's BitBlt then reads the device's BITMAP as it is,
//!   bmBits too, so a program that changes it between the two (Lunicus's
//!   LUNIFX.DLL, which points bmBits at each band of its frame and sets
//!   the size) has BitBlt draw from what it wrote.
//!
//! [`gdi_heap`] keeps such a view of GDI's heap in GDI's data segment,
//! and one for a Win32 process with [`super::Shim::Win31GdiHeap`].
//!
//! KERNEL's GetVersion gives 3.10 in the low word (0A03h: the major
//! version in the low byte) on Windows for Workgroups 3.11
//! (tests/win16/data/win31-vmm/), where Windows 95 and 98 give 16-bit
//! programs 3.95 (5F03h). INT 2Fh AX=1600h, which asks for enhanced
//! mode's version, gives 3.10 there too (AL 3, AH 0Ah), where Windows 95
//! gives 4.0. Some programs made for Windows 3.1 take only 3.1x: the
//! shop of the CHIP CD-ROM (ESD.EXE) stops with "only under Windows
//! 3.1x" otherwise. The shim ([`super::Shim::Win31Version`]) gives a
//! Win16 task 3.10 from both.
//!
//! Enhanced mode's VMM (WIN386) runs every Windows program in one
//! virtual machine, and some programs run code of their own at level 0
//! in it, through descriptors and call gates they write in the LDT. On
//! Windows for Workgroups 3.11 on 86Box, measured with probes
//! (tests/win16/data/win31-vmm/), they find:
//!
//! - an alias of the LDT, a level 3 data selector whose segment is the LDT,
//!   through which descriptors written take effect at once, call gates
//!   included. The "MS-DOS" extensions of INT 2Fh AX=168Ah give it
//!   (function 0100h); its number isn't fixed (00DFh on 86Box, 00A7h on
//!   qemu);
//! - VMM's pages from 80001000h on, which hold VMM's data, open to level 3
//!   and writable from there, with VMM's page directory among them at
//!   80038000h, which level 3 writes too;
//! - one set of debug registers for every task: what one task's level 0
//!   code writes in DR1 (the one probed) the other tasks read, one that
//!   yields and one started afterwards alike.
//!
//! The built-in Windows is Windows 98's, whose VMM is at C0000000h, and
//! each Win16 task here is a thread with debug registers of its own. The
//! shim ([`super::Shim::Win31Vmm`]) gives the Win16 process these three
//! when a task with it starts: the alias at 00F7h (`ldt::LDT_ALIAS`), which
//! 168Ah's "MS-DOS" entry gives; zeroed pages in VMM's place, writable and
//! open to level 3, since VMM's code isn't the built-in Windows', with the
//! page directory at 80038000h, writable as on Windows for Workgroups 3.11
//! (#3489 is what that leaves open); and shared debug registers.
//! `win16::task::win31_vmm` keeps them until the process ends, as they are
//! the machine's. Where they can't be given, `win16::task::bring_win31_vmm`
//! stops only a task that a game fix gives the shim to.
//!
//! USER's GetTickCount and GetCurrentTime, and SYSTEM.DRV's
//! GetSystemMSecCount, count the PC's timer ticks on Windows 3.1: their
//! milliseconds move on once a tick, every 54.925 ms (65536 of the PIT's
//! counts at 1193182 Hz), by 55 and about every thirteenth time by 54,
//! while MMSYSTEM's timeGetTime moves on every millisecond. Measured on
//! Windows for Workgroups 3.11 on 86Box (fixtures/probe-win16-ticks/):
//! forty changes in a row of each, and over 2000 ms of timeGetTime
//! GetTickCount and GetCurrentTime moved 1977 ms. The built-in Windows
//! gives them milliseconds that move on every millisecond, so a program
//! made for Windows 3.1 that waits for a time to pass finds it up to a
//! tick sooner, as the opening of The Vampire's Coffin does, whose every
//! scene waits so. The shim ([`super::Shim::Win31Ticks`]) gives a Win16
//! task Windows 3.1's milliseconds from all three
//! (`idle::win31_tick_count`), and its timeGetTime 4390 ms ahead of
//! them, moving on every millisecond, as on the probe's machine
//! (`idle::win31_mm_tick_count`).
//! Its timeSetEvent timers first come as a millisecond starts, as after
//! timeBeginPeriod(1) there (`winmm::timer::first_due`,
//! fixtures/probe-timer-phase).
//!
//! The times the task gets with its messages follow the same clock, so
//! that none runs ahead of the GetTickCount it reads, which a program
//! that subtracts one from the other would find a difference of some
//! four billion milliseconds: a timer's callback gets GetTickCount's
//! time, as Windows 3.1's DispatchMessage passes it (Microsoft KB
//! Q81592), and a message's time and GetMessageTime are Windows 3.1's
//! milliseconds at the time the message was stamped
//! (`win16::task_time`, `win16::task_now`). TOOLHELP's TimerCount stays
//! accurate to the millisecond, as KB Q81592 says it is on Windows 3.1,
//! and reads timeGetTime's clock. Windows for Workgroups 3.11 shows all
//! of these: a posted message's time and GetMessageTime are GetTickCount
//! when it was posted, a timer's callback gets the WM_TIMER's time, and
//! TimerCount moves on by 1 ms with timeGetTime (`msgtime.c` there). A
//! message keeps its time in whole milliseconds, so the task's
//! milliseconds count a tick from its first whole one
//! (`idle::win31_millis`): a message stamped in the millisecond in
//! which the tick falls has GetTickCount's time then.
//!
//! A timer comes at the first tick at which GetTickCount has moved on its
//! period since the timer's last message: one of 10 or 54 ms once a
//! tick, of 56 to 100 ms every second tick, of 1000 ms every nineteenth,
//! and one of 55 or 110 ms a tick later when a step of 54 ms falls in it
//! (`timers.c` there), with GetTickCount's time then (`msgtime.c`). The
//! built-in Windows sends it at its period, so a timer of 10 ms came five
//! times a tick, or with `window_timers=win98` at Windows 98's ticks, 55
//! ms apart (`idle::window_timer_due`). With the shim, the task's timers
//! come at Windows 3.1's ticks (`idle::win31_timer_due`), counted from
//! when the program takes the message. The probe takes each one at once,
//! so where Windows 3.1 counts from when one is taken late isn't known
//! (#3708).
//!
//! COMMDLG's file dialog differs too. Measured on Windows for Workgroups
//! 3.11 and Windows 98 on 86Box (fixtures/probe-old-file-dialog/), with
//! a file name of `C:\PRB\Report.DOC`: Windows 3.1's File name box shows
//! a 16-bit program's name in lower case (`c:\prb\report.doc`), and the
//! program finds it so in its lpstrFile after Cancel, where Windows 98's
//! shows it as the program gives it and leaves it in upper case after
//! Cancel. The shim ([`super::Shim::Win31FileDialog`]) gives a Win16
//! task Windows 3.1's (`comdlg32::old`).
//!
//! When a program destroys the active window, whose palette is in front on
//! a desktop of 256 colours, Windows for Workgroups 3.11 makes the default
//! palette the foreground one and sends WM_PALETTECHANGED, then activates
//! the next window. A palette realized behind afterwards gets its colours.
//! Windows 98 SE leaves the destroyed window's colours on the screen when
//! the next window has a palette too, even after DeleteObject of their
//! palette, so the other palette finds no entries free. Measured with one
//! program on both in 86Box (fixtures/probe-close-palette). Hell Cab's film
//! player closes a window that way before the first place, which stays black
//! and white on Windows 98 SE. The shim
//! ([`super::Shim::Win31PaletteAtDestroy`]) gives a Win16 task Windows 3.1's
//! (`user32::palette`).
//!
//! Some of Windows 3.1's calls take longer than Windows 98's, and a
//! program made for it can show more frames than it was made to. The
//! built-in Windows charges Windows 98 SE's time for converting DIBs
//! (`gdi32::upload`) and for KERNEL's resource functions
//! (`win16::resource`). Measured with the same probes on Windows for
//! Workgroups 3.11 on the 486DX2-66 of those results and on a Pentium
//! II 350, whose costs the families after the 486 take as `dib_costs`
//! and `win16::resource` say (fixtures/probe-gdi-upload and
//! fixtures/probe-win16-resource-time, each README's "Windows for
//! Workgroups 3.11"):
//!
//! - with S3's Windows 3.1 driver for the Trio64, each colour of a
//!   DIB's table is matched to the DC's palette on every SetDIBits,
//!   CreateDIBitmap with CBM_INIT, SetDIBitsToDevice and StretchDIBits
//!   call, 7.47 ms for 256 colours through the default
//!   palette on the 486 where Windows 98 SE took 0.25 ms, and 63.9 or 107
//!   ms for a picture of 416x158 through a palette selected in the DC,
//!   where Windows 98 SE took 6.84 ms. On desktops of 16 and 32 bits a
//!   pixel the table costs less and the palette nothing. The shim
//!   ([`super::Shim::Win31DibCosts`]) charges a Win16 task's calls that
//!   time ([`dib_costs`]).
//! - its LoadResource of a non-discardable resource of 8,100 bytes or
//!   more read it again in 7.14 ms and 65.0 ns a byte on the 486 in the
//!   probe's loop, where Windows 98 SE took 0.47 ms and 57.9 ns a byte,
//!   and the fixed costs of FindResource, SizeofResource and LockResource
//!   are under half of Windows 98's. The shim
//!   ([`super::Shim::Win31ResourceCosts`]) charges a Win16 task's calls
//!   that time (`win16::resource`).
//!
//! Konami's NFL Football converts and loads each frame of its helmet
//! animation with these calls (#4236, #4700).

pub mod dib_costs;
pub mod gdi_heap;

use super::{Shim, Shims};

/// The shims of Windows 3.1, for programs made for it.
pub const WIN31: Shims = Shims::of(&[
    Shim::Win31GdiHeap,
    Shim::Win31Version,
    Shim::Win31Vmm,
    Shim::Win31Ticks,
    Shim::Win31FileDialog,
    Shim::Win31DibCosts,
    Shim::Win31ResourceCosts,
    Shim::Win31PaletteAtDestroy,
]);
