# AVIFileOpen on Windows 98 SE

`avi-open-win98.c` runs against Microsoft's AVIFIL32.DLL. Its output,
from Windows 98 SE in 86Box, is `avi-open-win98.txt` (CRLF converted to
LF). The first line compares the function addresses returned for the
name and the ordinal. Each result gives the HRESULT in hex and the
output pointer (null, unchanged from the sentinel 1, or an object). The
'first mode' lines give the open mode in hex instead of an HRESULT.
Every second open requests read access with OF_SHARE_DENY_NONE while
the first open still holds the file.

## The A and W sections

After each successful default-handler open of CLIP.AVI through check(),
the share R, W and RW lines report whether another CreateFileA reader
can open it sharing reads only, writes only or both. With OF_WRITE and
OF_READWRITE only RW works. With OF_READ both R and RW work. This shows
the access reserved while the AVI file is open.

The writer check opens the same file with CreateFileA for write access
while sharing reads and writes. Only 0x10 and 0x20 block it. The reader
check uses CreateFileA while the new file is held exclusively. Both
write and read/write opens of CLIP.AVI succeed. BAD.AVI returns
AVIERR_BADFORMAT.

For each of A and W the standard AVI handler opens the file. An unknown
CLSID returns REGDB_E_CLASSNOTREG even with OF_CREATE. With
OF_SHARE_EXCLUSIVE (0x10) or OF_SHARE_DENY_READ (0x30), a second reader
gets AVIERR_FILEOPEN. The failed creates leave TESTA.AVI and TESTW.AVI
readable. Both stream open wrappers leave the output pointer unchanged
for an unknown handler, where the file calls clear it.

## The X section

- OUTA.AVI and OUTW.AVI, made with OF_CREATE and released with no
  stream, are 0 bytes long. The probe reads each file's size and an
  FNV-1a hash of its bytes with CreateFileA, GetFileSize and ReadFile
  ('size' and 'fnv' lines).
- A wide name is converted with the ANSI code page (1252): U+2019 opens
  the file whose name has byte 92h, and U+0416, which code page 1252
  lacks, gives AVIERR_FILEOPEN.
- OF_CREATE over a file that is there ('over'), released with no
  stream, leaves the file as it was: same size and hash as CLIP.AVI.
- While an OF_WRITE or OF_READWRITE open holds CLIP.AVI, another reader
  and another writer can open it.
- A create holds the new file with no sharing in every sharing mode
  ('create mode' 1001h to 1041h): another reader and another writer are
  both refused.
- The mode values 50h, 60h and 70h share reads and writes, as
  OF_SHARE_DENY_NONE does.
- After a compatibility-mode open, the same process can open the file
  again with OF_SHARE_DENY_WRITE, OF_SHARE_EXCLUSIVE or compatibility
  mode ('same' lines). Another process, the probe started again as
  'child MODE', can open it in compatibility mode, with
  OF_SHARE_DENY_WRITE and with OF_SHARE_DENY_NONE ('child' lines, the
  child's HRESULT as its exit code). It can open it in compatibility
  mode and with OF_SHARE_DENY_NONE while the first open has
  OF_SHARE_DENY_NONE or OF_SHARE_DENY_WRITE, and in neither while it
  has OF_SHARE_EXCLUSIVE.
- AVIFileInfoA reports dwFlags 0 and dwCaps 3 (AVIFILECAPS_CANREAD and
  AVIFILECAPS_CANWRITE) and AVIStreamInfoA reports dwCaps 0, for opens
  with OF_READ, OF_READWRITE and OF_WRITE alike ('edit' lines).
  AVIFileCreateStreamA on an existing file opened with OF_READWRITE
  gives AVIERR_UNSUPPORTED, and leaves EDIT1.AVI as it was.
  AVIStreamWrite to the stream of an existing file opened with OF_WRITE
  succeeds, and changes EDIT2.AVI's bytes.
- The WAVE file handler, {00020003-0000-0000-C000-000000000046}, gives
  AVIERR_FILEREAD for CLIP.AVI and opens a WAVE file, which the default
  handler opens too.
- AVIStreamOpenFromFileA leaves its output pointer unchanged for a
  missing file and for BAD.AVI.

## Repeating the probe

The probe makes its inputs other than CLIP.AVI itself, at the root of
C: CLIP.AVI is the 262 bytes that `rgb555_avi()` in
`tests/win32/win32_winmm_tests.rs` returns. It needs a Western
installation (ANSI code page 1252). Build it with MinGW-w64:

```
i686-w64-mingw32-gcc -O1 -fno-builtin -fno-tree-loop-distribute-patterns \
    -fno-stack-protector -nostdlib -mwindows -Wl,-e,_entry \
    -o AVIPROBE.EXE avi-open-win98.c -lkernel32
```

Run it in 86Box with `tools/guest_probe.py` (docs/guest-probes.md) on
the standard Windows 98 SE machine:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put AVIPROBE.EXE='C:\AVIPROBE.EXE' --put CLIP.AVI='C:\CLIP.AVI' \
    --run 'C:\AVIPROBE.EXE' --log 'C:\AVIPROBE.TXT' --done end \
    --out avi-open-win98.txt
```

The log here came from that machine with 86Box 6.0 (build 9001). The
lines before X are the same as those of an earlier run of the A and W
sections on Windows 98 SE booted in rust-dos.
