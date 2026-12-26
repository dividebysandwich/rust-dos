# DirectDraw Blt and BltFast from a source that isn't a surface

Jane's F/A-18 Simulator's Instant Action screen calls Blt with
DDBLT_WAIT | DDBLT_ROP (SRCCOPY) from a source surface pointer it never
set: NULL first, then 8Dh and 63h. This probe asks what DirectDraw on
Windows 98 SE does with such a source.

`ddbad.c` makes two 32x32 system-memory surfaces in a normal
(windowed) cooperative level, then calls Blt into one of them from a
surface, from NULL, from zeroed heap memory, from 8Dh, from 63h and
from 7FFE0000h (no memory there), with and without DDBLT_ROP, and then
BltFast from a surface and from the same bad pointers. It writes each
line before the call and the HRESULT after it, so a call that ends the
program leaves its line unfinished. The log is `C:\PRB\DDBAD.TXT`.

`build.cmd` builds `DDBAD.EXE` with Visual Studio 2019's compiler in an
x86 developer command prompt, without the C runtime, and sets its
subsystem version to 4.0 with `../probe-kernel32-win98/subsys.py`. The
build that ran had the XXH3-128 4efdae8dbb19814104679d4f6bab2281.

## The runs

Windows 98 SE in 86Box on the standard machine, with
`tools/guest_probe.py`:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put ddbad.exe='C:\PRB\DDBAD.EXE' --run 'C:\PRB\DDBAD.EXE' \
    --log 'C:\PRB\DDBAD.TXT' --done done --settle 40 --timeout 300
```

- `results-win98se-86box.txt`: this source. Every Blt from a source
  that isn't a surface returns DDERR_INVALIDPARAMS (80070057), the
  pointers that can't be read (8Dh, 63h, 7FFE0000h) included, and the
  program goes on. BltFast from zeroed heap memory ends the program,
  so the BltFast lines after it never run.
- `results-win98se-86box-first.txt`: the first version of the probe,
  which called BltFast from NULL before the heap memory. That call
  ended the program too, so the probe no longer makes it.

So Blt checks its source pointer and BltFast doesn't. rust-dos before
this change gave DDERR_INVALIDOBJECT (88760082) for the heap memory,
and the Blt from 8Dh ended the program with a page fault at 8Dh.
