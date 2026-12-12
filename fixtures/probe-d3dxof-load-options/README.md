# The load options of IDirectXFile::CreateEnumObject on Windows 98 SE

Wine's conformance test `d3dxof/d3dxof.c` (tests/conformance) calls
`CreateEnumObject` with the options `0xFFFFFFF0 | DXFILELOAD_FROMMEMORY`
at line 202 and wants the file read from memory, which it is on Windows
98 SE. The built-in D3DXOF refused any option but the five values
`dxfile.h` names. This probe asks the real D3DXOF which bits it reads,
and what it does with each source.

`xopts.c` registers a template, then opens a text X file from a file it
writes (`C:\XOPTS\PROBE.X`), from a resource of its own (`probe.x` as
RCDATA 300, `xopts.rc`) and from memory, each with its own option,
with the bits above the low 4 set, with 0x10 added, and with other
sources' bits added, and an IStream from CreateStreamOnHGlobal holding
the same text with the stream's option and others. It then gives a
resource whose name, or type, points to reserved memory that can't be
read, and one whose name isn't there, and opens the file through URLs
of several forms. It first logs Windows' version, d3dxof.dll's and
DirectX's (the registry's `Version`). For each call it logs the result
and the name of the first object read, which says which source was
read.

`build.sh` builds `XOPTS.EXE` with MinGW's compiler and resource
compiler, without a C runtime, as Windows 98's MSVCRT.DLL lacks what
MinGW's startup code imports. The program loads `d3dxof.dll` with
LoadLibrary.

## The runs

Windows 98 SE (Windows 4.10, build 2222) on the standard machine of
[guest-probes.md](../../docs/guest-probes.md) in 86Box 6.0, with
nothing changed by `--set`, twice:

- as installed, with DirectX 6.1a (registry 4.06.03.0518):
  `results-win98se-86box.txt`;
- with the DirectX 9.0c redistributable of October 2006 installed
  (registry 4.09.00.0904), the last DirectX for Windows 98:
  `results-win98se-dx9c-86box.txt`.

Both logs have CRLF turned into LF. The command, with the image of
each system:

```
rust-dos-lock shared --name guest-probe-xopts -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put XOPTS.EXE='C:\XOPTS\XOPTS.EXE' --run 'C:\XOPTS\XOPTS.EXE' \
    --log 'C:\XOPTS\XOPTS.TXT' --done done \
    --out fixtures/probe-d3dxof-load-options/results-win98se-86box.txt
```

## One d3dxof.dll from Windows 98 SE to DirectX 9.0c

Both runs load d3dxof.dll 4.6.2.436, and their logs differ only in
DirectX's version. `compare_dlls.py` compared four copies of the file,
and `dll-comparison.txt` is its output: Windows 98 SE's, taken from the
system folder of the image the first run used; the one in the system
folder after DirectX 9.0c's setup, from the second run's image; and those
in `directx.cab` of the DirectX 8.0a and 9.0c (October 2006)
redistributables.

- The system folder's copy has the same SHA-1 before and after DirectX
  9.0c's setup, which leaves Windows 98 SE's file in place.
- All four are version 4.6.2.436. The two in the cabinets were linked at
  the same time (8 January 1999). Mapped as the loader maps them, at one
  base address, all four have the same sections, the same relocations,
  and the same code, data and resources, apart from the import address
  table, the import descriptors' time stamps and the debug directory.
  Windows 98 SE's copy has another base address, file alignment and link
  time stamp, as a DLL that Windows' setup rebased and bound has.

So these logs show what a program gets on Windows 98 SE with DirectX
6.1a or 9.0c. DirectX 8.0a's file is the same build, which is what the
built-in D3DXOF assumes for Windows 95 with DirectX 8.0a; that system
wasn't run.

## Results

The bits above the low 4 don't count: 0xFFFFFFF0 and 0x10 read a file,
0xFFFFFFF1 and 0x11 the resource, 0xFFFFFFF2 and 0x12 memory,
0xFFFFFFF4 and 0x14 give the stream's answer, and 0x18 and 0xFFFFFFF8
read a URL. Of the low 4, D3DXOF takes the resource's bit (1) first,
then the memory's (2), then the URL's (8), then the stream's (4):

- 3, 5, 7, 9, 0xB, 0xD and 0xF read a resource; a DXFILELOADMEMORY
  given with 3, 5, 7, 0xB, 0xD or 0xF, or an IStream given with 5,
  fails with DXFILEERR_RESOURCENOTFOUND (0x8876035A);
- 6, 0xA and 0xE read memory; an IStream given with 6 is read as a
  DXFILELOADMEMORY and fails with DXFILEERR_BADFILETYPE (0x8876035D);
- 0xC takes the URL: an IStream given with it fails with
  DXFILEERR_URLNOTFOUND (0x8876035B);
- 4 with a valid IStream gives DXFILEERR_NOTDONEYET (0x88760358), with
  high bits or without.

A resource whose name or type points to memory that can't be read
fails as one that isn't there, with DXFILEERR_RESOURCENOTFOUND.

With the URL's bit, `file:///C:/XOPTS/PROBE.X`,
`FILE:///C:/XOPTS/PROBE.X`, `file://C:\XOPTS\PROBE.X`,
`file:C:\XOPTS\PROBE.X`, `file:///C:/XOPTS/PROBE%2EX` and the plain path
`C:\XOPTS\PROBE.X` read the file. A file that isn't there, through a
`file:` URL or a path, and `\XOPTS\PROBE.X`, a path without a drive,
give DXFILEERR_URLNOTFOUND, as does `http://127.0.0.1/PROBE.X` on this
machine, which has no network.

The enumerator is NULL after each failure.
