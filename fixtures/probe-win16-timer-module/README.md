# Win16 KERNEL GetModuleHandle for TIMER

QTMOD.EXE checks the bare name TIMER before loading a module that
matches it. The probe records the calling code selector and result
from the EXE and then from QTCALL.DLL. It also checks case, extension
and path variants, followed by a lookup with TIMER.DLL loaded.

Build with Open Watcom from this folder:

```sh
wcl -bt=windows -l=windows -zW qtmod.c
wcl -bt=windows -bd -l=windows_dll -fe=qtcall.dll qtcall.c
wcl -bt=windows -bd -l=windows_dll -fe=timer.dll qtcall.c
```

Put QTMOD.EXE and both DLLs in C:\ and run QTMOD.EXE. The program writes
C:\QTMOD.TXT. The results from Windows 98 SE in 86Box show that the
bare name gives the caller's selector if no matching module is
loaded. With TIMER.DLL loaded, both names give its module handle.
The numeric selectors and handles depend on the run.
