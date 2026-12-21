# AVIFileOpen on Windows 98 SE

`avi-open-win98.c` runs against Microsoft's AVIFIL32.DLL. Its output is
`avi-open-win98.txt` (CRLF converted to LF). The first line compares the
function addresses returned for the name and the ordinal. Each result
gives the HRESULT in hex and the output pointer (null, unchanged from
the sentinel 1, or an object). The 'first mode' lines give the open
mode in hex instead of an HRESULT. The second open requests read access
with OF_SHARE_DENY_NONE while the first reader still holds the file.

After each successful default-handler open of CLIP.AVI through check(),
the share R, W and RW lines report whether another CreateFileA reader
can open it sharing reads only, writes only or both. With OF_WRITE and
OF_READWRITE only RW works. With OF_READ both R and RW work. This shows
the access reserved while the AVI file is open.

The writer check opens the same file with CreateFileA for write access
while sharing reads and writes. Only 0x10 and 0x20 block it. The reader
check uses CreateFileA while the new file is held exclusively. Both
write and read/write opens of CLIP.AVI succeed. The probe releases these
objects without editing streams. BAD.AVI returns AVIERR_BADFORMAT.

For each of A and W the standard AVI handler opens the file. An unknown
CLSID returns REGDB_E_CLASSNOTREG even with OF_CREATE. With OF_SHARE_EXCLUSIVE
(0x10) or OF_SHARE_DENY_READ (0x30), a second reader gets AVIERR_FILEOPEN.
The modes are described in Microsoft Learn, [AVIFileOpenW, Parameters](
https://learn.microsoft.com/en-us/windows/win32/api/vfw/nf-vfw-avifileopenw).
The failed creates leave TESTA.AVI and TESTW.AVI readable. Both stream
open wrappers leave the output pointer unchanged for an unknown handler,
where the file calls clear it. The two creates with the default handler
return success. After release without adding streams, the directory entries
reported by `tools/fat_image.py run.img ls /` were:

```
OUTA.AVI              0  OUTA.AVI
OUTW.AVI              0  OUTW.AVI
```

## Repeating the probe

Use a disposable copy of the installed system. The probe creates files
at the root of C. Compile as a 32-bit Windows executable, for example
with an x86 MSVC toolchain:

```
cl /O1 /GS- /c avi-open-win98.c
link /entry:entry /nodefaultlib /subsystem:windows,4.0 /out:AVIPROBE.EXE avi-open-win98.obj kernel32.lib
```

Use the 262 bytes returned by `rgb555_avi()` in
`tests/win32/win32_winmm_tests.rs` for both CLIP.AVI and café.avi at the
root of C. Make two more copies named TESTA.AVI and TESTW.AVI for
the unknown-handler creates. Write the ten ASCII bytes `not an AVI` to
BAD.AVI without a newline. Use a Western installation (ANSI code page 1252). Place
AVIPROBE.EXE in the Windows Startup folder and boot. After it exits,
read AVIPROBE.TXT with `python3 tools/fat_image.py run.img get
AVIPROBE.TXT out.txt`. Check for the closing `end` line.

## Provenance

The run used an existing English Windows 98 SE installation with
DirectX 8.1, booted from its own copy of the installed image in a
local build at 55d00cb8. The probe was compiled with Clang targeting
i686-pc-windows-msvc and linked with LLD. The relevant settings were:

```ini
[emulator]
cpu=pentium_ii
machine=svga_voodoo3
memsize=128
win32=false
cycles=25000
game_fixes=false
version_check=false
[drives]
C=run.img -boot -inplace
```

The emulator logged `[BOOT] Booting from drive C: (unit 80h)`.

Under "Real systems booted in rust-dos" in docs/real-behaviour.md,
the HRESULTs and output pointers are category 1, export lookup is
category 2, and files on the installed disk are category 5. Windows
loads its own DLL, resolves names and classes, and handles sharing in
its own file tables. All inputs are probe data on the installed FAT
disk. No result uses CD data, display output, timing, or emulated
device properties. The built-in Windows implementation is off.
