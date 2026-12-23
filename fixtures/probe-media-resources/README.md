# The video codecs a Windows 98 SE lists

Setups tell whether a video codec is installed by its key under
`HKLM\System\CurrentControlSet\Control\MediaResources\icm`, by its line
in SYSTEM.INI's `[drivers32]`, by its file in the system directory, or
with ICInfo. Ancient Evil's setup opens `icm\vidc.IV50`, and without it
says that the Indeo 5 drivers aren't installed.

`codecs.c` writes all four to `C:\PRB\CODECS.TXT`. Build it with
MinGW-w64:

```
i686-w64-mingw32-gcc-win32 -O1 -mwindows -o CODECS.EXE codecs.c \
    -lvfw32 -lversion
```

`results-win98se-86box.txt` is from the Windows 98 SE image of
`docs/guest-probes.md` in 86Box. It has the registry branch's `icm` key.
The branch's other keys (sound devices, MCI and audio codecs) are left
out at the `...`.

- The Indeo 5, Indeo 3.1 and 3.2, Cinepak, Video 1, RLE and VDOWave
  drivers are listed, each with a description and its file's name.
- Indeo 4 isn't: there is an `IR41_32.AX`, a DirectShow filter, but no
  `IR41_32.DLL`, no `vidc.IV41` and no IV41 in ICInfo's list.

rust-dos's registry has the keys of the codecs it decodes
(`src/win32/registry.rs`). RLE and VDOWave aren't among them.
