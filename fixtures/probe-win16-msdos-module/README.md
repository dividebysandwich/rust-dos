# Win16 KERNEL GetModuleHandle for MSDOS and resident names

Build the probe with three different NE resident names using Open Watcom:

```sh
wcl -bt=windows -l=windows -fe=modquery.exe msdosmod.c
wcl -bt=windows -l=windows -fe=msdos.exe msdosmod.c
wcl -bt=windows -l=windows -fe=timer.exe msdosmod.c
```

For each run, place one build in the guest as C:\MSDOSMOD.EXE and run it
on a clean Windows 98 SE image. Read C:\MSDOSMOD.TXT. Open Watcom uses
the build's output basename as the NE resident module name. Using the
same guest path makes the resident name the only lookup difference.

In 86Box, the MODQUERY and TIMER builds gave 1 for the bare MSDOS
name. Handle 1 has zero usage. Its filename call returns zero and
clears the first byte of a prefilled buffer. The MSDOS build returned
its own module handle, as the TIMER build did for the bare name TIMER.

A bare resident name matches independently of the filename. A path or
extension only matches by the actual basename, MSDOSMOD.EXE in these
runs. The numeric selectors and handles vary.

Build the sentinel probe and a DLL with no automatic data segment:

```sh
wcl -bt=windows -l=windows sentinel.c
wasm -fo=nodata.obj nodata.asm
wlink format windows dll name nodata.dll file nodata.obj export MARKER.1=marker
```

Put SENTINEL.EXE and NODATA.DLL in C:\ and run SENTINEL.EXE to produce
SENTINEL.TXT. It checks numeric lookup, procedure lookup with both
forms of a real DLL export, freeing the sentinel while the DLL is
loaded, and name and filename buffers of sizes zero, one and eight.
It also checks module pointers, expected Windows version, and heap
spaces with the caller as a positive control. KRNL386.EXE finds KERNEL.
