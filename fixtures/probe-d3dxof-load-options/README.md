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
the same text with the stream's option and others, logging the
stream's position and references after each call. It then gives a
resource whose name, or type, points to reserved memory that can't be
read, and one whose name isn't there, opens the file through URLs of
several forms, a few of them before it calls CoInitialize, and gives
NULL and unreadable sources in child processes. It first logs Windows'
version, d3dxof.dll's and DirectX's (the registry's `Version`). For
each call it logs the result and the name of the first object read,
which says which source was read.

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

`results-rust-dos.txt` is the same probe on rust-dos's built-in
Windows 98 SE, run by the same script with `--no-86box --rust-dos` on
a build of this pull request. It is the same as
`results-win98se-dx9c-86box.txt`, line for line. On main, the probe
ends at its first URL, which main's D3DXOF didn't read.

## One d3dxof.dll from Windows 98 SE to DirectX 9.0c

Both runs load d3dxof.dll 4.6.2.436, and their logs differ only in
DirectX's version. `compare_dlls.py` compared five copies of the file,
and `dll-comparison.txt` is its output: Windows 98 SE's, taken from the
system folder of the image the first run used; the ones in the system
folder after DirectX 8.0a's setup and after 9.0c's, each installed with
`DXSETUP.EXE /silent` and a restart on a copy of that image; and those
in `directx.cab` of the DirectX 8.0a and 9.0c (October 2006)
redistributables.

- The system folder's copy has the same SHA-1 before and after each
  setup: both leave Windows 98 SE's file, which has their own version,
  in place, and DirectX 8.0a's WININIT.INI, kept as WININIT.SAV, names
  no D3DXOF.DLL.
- All five are version 4.6.2.436. The two in the cabinets were linked
  at the same time (8 January 1999). Mapped as the loader maps them, at
  one base address, all have the same sections, the same relocations,
  and the same code, data and resources, apart from the import address
  table, the import descriptors' time stamps and the debug directory,
  which the output lists by address. Windows 98 SE's copy has another
  base address, file alignment and link time stamp, as a DLL that
  Windows' setup rebased and bound has.

So these logs show what a program gets on Windows 98 SE with DirectX
6.1a, 8.0a or 9.0c. DirectX 8.0a's file is the same build, which is
what the built-in D3DXOF assumes for Windows 95 with DirectX 8.0a; that
system wasn't run.

## Results

d3dxof.dll's version resource has one translation, 040904E4, whose
FileVersion string is `4.06.02.0436`, in both runs.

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

With the URL's bit, these read the file: `file:///C:/XOPTS/PROBE.X`,
`FILE:///C:/XOPTS/PROBE.X`, `file://C:\XOPTS\PROBE.X`,
`file:C:\XOPTS\PROBE.X`, `file:/C:/XOPTS/PROBE.X`,
`file:////C:/XOPTS/PROBE.X`, `file://localhost/C:/XOPTS/PROBE.X`,
`file://LOCALHOST/C:/XOPTS/PROBE.X`, `file:localhost/C:/XOPTS/PROBE.X`,
`file:///C|/XOPTS/PROBE.X`, `file:///C:/XOPTS/PROBE.X?x=1`,
`file:///C:/XOPTS/PROBE%2EX`, `file:C:PROBE.X`, and the paths
`C:\XOPTS\PROBE.X`, `C:\XOPTS\PROBE%2EX`, `C:\XOPTS\PROBE.X?x=1` and
`C:PROBE.X` (with `C:\XOPTS` the current folder). The files `A#B.X`
and `A%2GB.X`, which the probe writes, are read through
`file:///C:/XOPTS/A#B.X`, `C:\XOPTS\A#B.X`, `file:///C:/XOPTS/A%2GB.X`
and `C:\XOPTS\A%2GB.X`: a `#`, and a `%` without two hex digits, stay
part of the name.

These give DXFILEERR_URLNOTFOUND: a file that isn't there, through a
`file:` URL or a path, `file:///C:/XOPTS/PROBE.X#x`,
`file:///C:/XOPTS/PROBE%2GX`, the folder `file:///C:/XOPTS/`,
`file:///localhost/C:/XOPTS/PROBE.X`, the names `\XOPTS\PROBE.X`,
`PROBE.X`, `\\PROBE\SHARE\PROBE.X`, `C|\XOPTS\PROBE.X` and
`localhost/C:/XOPTS/PROBE.X`, and the URLs `http://127.0.0.1/PROBE.X`,
`http://probe.invalid/PROBE.X`, `https://127.0.0.1/PROBE.X`,
`ftp://127.0.0.1/PROBE.X`, `gopher://127.0.0.1/PROBE.X`,
`res://XOPTS.EXE/300`, `res://XOPTS.EXE/#10/#300`,
`res://C:\XOPTS\XOPTS.EXE/#10/#300` (RCDATA 300 is in the program) and
`about:blank`, on this machine, which has no network. A `file:` URL, a
path and the http URL give the same before the program calls
CoInitialize. A `file:` URL given with 0xC, 0x1C or 0xFFFFFFFC is read
as a URL.

More forms, from the last section of the logs:

- `localhost` is a host after no slashes, two or four
  (`file:localhost/C:/…`, `file:////localhost/C:/…`, and
  `file://localhost\C:\…` with a backslash, read the file), and not
  after one or three (`file:/localhost/C:/…` and
  `file:///localhost/C:/…` give DXFILEERR_URLNOTFOUND).
- In a `file:` URL, `|` after the drive letter is taken as `:` after
  zero to three slashes, after `localhost/`, and escaped as `%7C`
  (`file:C|\…`, `file:/C|/…`, `file://C|/…`, `file:///C%7C/…`). The
  colon may be escaped there (`file:///C%3A/…`), but a plain path
  `C%3A\XOPTS\PROBE.X` isn't found.
- Escapes are decoded: with a file named `B%41.X` and none named `BA.X`,
  `C:\XOPTS\B%41.X` and `file:///C:/XOPTS/B%41.X` aren't found; once
  the probe writes `BA.X`, both read it. In a `file:` URL `%5C` is a
  `\` and the name ends at an escaped NUL (`PROBE.X%00x` reads
  `PROBE.X`); in both the name ends at an escaped `?` (`PROBE.X%3Fx`).
  A `%` without two hex digits after it stays (`A%G2B.X`, `T%` and
  `T%4`, which the probe writes, are read).
- Options 0x10 and 0xFFFFFFF0 read a file: `file:///C:/XOPTS/PROBE.X`
  given with them gives DXFILEERR_FILENOTFOUND, as does a missing name.

The enumerator is NULL after each failure. After each call with an
IStream, the stream's position is still 0 and it has one reference, as
before the call.

Each source that can't be read runs in a child process of the probe
(`XOPTS.EXE N`), whose exit code is the call's result, or the
exception's code if the call raised one:

- a NULL source gives DXFILEERR_BADVALUE (0x88760353) under each of
  the options 0, 1, 2, 4 and 8;
- a pointer to reserved memory gives DXFILEERR_FILENOTFOUND
  (0x88760359) as a file's name and DXFILEERR_NOTDONEYET as a stream,
  and raises an access violation (C0000005) as a DXFILELOADRESOURCE, a
  DXFILELOADMEMORY or a URL;
- a DXFILELOADMEMORY whose lpMemory points to reserved memory raises an
  access violation.
