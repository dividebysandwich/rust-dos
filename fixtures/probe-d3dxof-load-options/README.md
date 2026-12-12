# The load options of IDirectXFile::CreateEnumObject on Windows 98 SE

Wine's conformance test `d3dxof/d3dxof.c` (tests/conformance) calls
`CreateEnumObject` with the options `0xFFFFFFF0 | DXFILELOAD_FROMMEMORY`
at line 202 and wants the file read from memory, which it is on Windows
98 SE. The built-in D3DXOF refused any option but the five values
`dxfile.h` names. This probe asks Windows 98 SE's D3DXOF (DirectX 6.1)
which bits it reads.

`xopts.c` registers a template, then opens a text X file from a file it
writes (`C:\XOPTS\PROBE.X`), from a resource of its own (`probe.x` as
RCDATA 300, `xopts.rc`) and from memory, each with its own option,
with the bits above the low 4 set, with 0x10 added, and with other
sources' bits added, and an IStream from CreateStreamOnHGlobal holding
the same text with the stream's option and others. It first logs
Windows' version and d3dxof.dll's. For each call it logs the result and the name of the
first object read, which says which source was read.

`build.sh` builds `XOPTS.EXE` with MinGW's compiler and resource
compiler, without a C runtime, as Windows 98's MSVCRT.DLL lacks what
MinGW's startup code imports. The program loads `d3dxof.dll` with
LoadLibrary.

## The run

Windows 98 SE (Windows 4.10, build 2222, DirectX 6.1) on the standard
machine of [guest-probes.md](../../docs/guest-probes.md) in 86Box 6.0,
with nothing changed by `--set`. The log is `results-win98se-86box.txt`,
with CRLF turned into LF:

```
rust-dos-lock shared --name guest-probe-xopts -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put XOPTS.EXE='C:\XOPTS\XOPTS.EXE' --run 'C:\XOPTS\XOPTS.EXE' \
    --log 'C:\XOPTS\XOPTS.TXT' --done done \
    --out fixtures/probe-d3dxof-load-options/results-win98se-86box.txt
```

## Results

The log starts with Windows' version and d3dxof.dll's: 4.10.2222 and
4.6.2.436, DirectX 6.1's D3DXOF.

The bits above the low 4 don't count: 0xFFFFFFF0 and 0x10 read a file,
0xFFFFFFF1 and 0x11 the resource, 0xFFFFFFF2 and 0x12 memory, and
0xFFFFFFF4 and 0x14 give the stream's answer. Of the low 4, D3DXOF takes
the resource's bit (1) first, then the memory's (2), then the URL's (8),
then the stream's (4):

- 3, 5, 7 and 9 read a resource; a DXFILELOADMEMORY or an IStream given
  with 3, 5 or 7 fails with DXFILEERR_RESOURCENOTFOUND (0x8876035A);
- 6, 0xA and 0xE read memory; an IStream given with 6 is read as a
  DXFILELOADMEMORY and fails with DXFILEERR_BADFILETYPE (0x8876035D);
- 0xC takes the URL: an IStream given with it fails with
  DXFILEERR_URLNOTFOUND (0x8876035B);
- 4 doesn't read the stream: DirectX 6.1's D3DXOF returns
  DXFILEERR_NOTDONEYET (0x88760358) for it, with high bits or without.

The enumerator is NULL after each failure. A URL that can be read
wasn't tried.
