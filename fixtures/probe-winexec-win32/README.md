# What WinExec gives a 16-bit program for a Win32 one on Windows 98

This probe was for #3255. America Rock's setup, an InstallShield 3
script, starts QuickTime's 32-bit installer with WinExec and waits for
it by looking, with EnumWindows, for a window whose GWW_HINSTANCE is
the value WinExec returned. The probe asks Windows 98 what that value
is, and whether a window of the new program gives it.

`w16exec.c` starts NOTEPAD.EXE (a Win32 program on Windows 98) with
WinExec, then WINHELP.EXE (a 16-bit one). For each it logs:

- WinExec's value and the milliseconds the call took;
- for that value, GetModuleUsage, GetModuleFileName, IsTask, GetExePtr
  (KERNEL.133), and what GetModuleHandle gives for the module's name;
- TOOLHELP's task list: each task's handle, instance, module and name;
- the first top-level window whose GWW_HINSTANCE is the value, found
  within 10 s, with its class, GetWindowTask and IsTask of that task;
  if there is none, the windows of the program's class.

It then closes the program's window with WM_CLOSE and writes
`W16EXEC.TXT` in its own folder. It looks for no particular result.

`W16EXEC.EXE` was built with Open Watcom 2.0 beta (the build of
2026-10-01). With the compiler's folder in `WATCOM`, `build.sh` builds
it in the current folder.

## The run

Windows 98 SE (GetVersion 070A5F03, as Windows 98 reports to a 16-bit
program) ran in 86Box 6.0 on an ax6bc board with a Pentium II at
350 MHz and 128 MB, from a copy of an installed disk image. The program
ran from the `run=` line of `WIN.INI`. Its log is
`results-win98se-86box.txt`, with CRLF turned into LF.

## Results

- **WinExec of the Win32 program returned 2EAF**, after 1217 ms, and
  the module of that handle is the Win32 program's: TOOLHELP lists a
  task Notepad, task and instance 2ECE, whose module is 2EAF.
  GetModuleUsage(2EAF) was 1 and GetModuleFileName gave
  `C:\WINDOWS\NOTEPAD.EXE`. GetExePtr gave 2EAF back, IsTask(2EAF) was
  0, and GetModuleHandle("NOTEPAD") found no module.
- **Notepad's window gave 2EAF for GWW_HINSTANCE**, 66 ms after WinExec
  returned, and GetWindowTask gave its task, 2ECE. So a 16-bit program
  that looks for a window with the instance WinExec returned finds the
  Win32 program's.
- WinExec of WINHELP.EXE returned 2C26, the instance of the 16-bit task
  WINHELP. That program is a stub that starts WINHLP32, and no window
  had GWW_HINSTANCE 2C26 in 10 s; the probe listed no window of class
  MS_WINHELP either. This part doesn't bear on the change.

The built-in Windows of rust-dos gives a Win32 program that WinExec
starts a 16-bit handle of its own in the same way (`win16::task`'s
`alias_win32`): WinExec returns it, the program's windows give it for
GWW_HINSTANCE, GetModuleUsage counts it 1 while the program runs, and
GetModuleFileName and GetExePtr give its path and itself. A Win32
program that a 16-bit one didn't start this way has no such handle
there.
