# Star Wars: Anakin's Speedway, Tatooine driving

Use the original `ANAKIN_S_SPEEDWAY` CD, version 1.0, with a Typical
install at the default destination in built-in Windows 98 SE. Leave the
DirectX reinstall unchecked. Then extract the CD's unmodified DirectX 7
`DSOUND.VXD` from its `DirectX.cab` to `C:\WINDOWS\SYSTEM\DSOUND.VXD`:
`files.json` lists that file's hash, so the runner refuses an install
without it, and a file on the drive wins over the built-in Windows' own
`DSOUND.VXD`. Give the runner the installed C: as `game` and the ISO as
`disc`.

Run `driving.plan.json` with `--setup voodoo3`. The plan waits for the
title and then for the Tatooine frame before skipping the tutorial,
selecting speed 3 and clicking the fuel gauge. It uses built-in
Windows 98 SE, Voodoo3 software, Pentium II, 64 MB and 120,000 cycles,
starting at `1999-12-13 12:00:00`. The frame waits depend on the title
and track drawing the same pixels. A branch that changes those
screens may need a new expected frame.

On `00cebe3105511fbcb7792756a5cf697e7a5b1c82`, the Win32 trace
from power-on to 94 s counts 8,941 `IDirectSoundBuffer_GetCurrentPosition`
calls, 389 `IDirectSoundBuffer_Lock` calls and 191
`IDirectSoundBuffer_SetPan` calls, including the trace's "more" lines.
The timer on the track reads 00:08 at 74 s and 00:28 at 94 s.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 29900 | 29900000000 | 3405162056 | none | `bb37c7b645b32c2e1ae0981235c671a8` | 26108 |
| title+100 | 30010000000 | 3418361876 | `54d655f7011cc45f7f2a2bcbda464dee` | `9b51a7f344d0d70f8d2e156e25f81e41` | 11979 |
| track+330 | 60000000000 | 6964940671 | `7fc20918e7040fb9c7702848ca6a1ec0` | `279203d909ecd0ebf66e88dd4a44341b` | 17590 |
| track+5330 | 65000000000 | 7553054476 | `2252f1518eecaa9a6c9ef80703259d9c` | `43546f3a52b44109a573d2fb3d08aec3` | 14457 |
| track+14330 | 74000000000 | 8609616127 | `cb39c725d9dd5c761b9dbb6689ec8903` | `6f797017eebc834072725401e171537a` | 29212 |
| track+24330 | 84000000000 | 9785777954 | `d734738ceb775efb47eabcbcfcf6e7b5` | `4009ef05ea6c31eb83669c8065b0a81b` | 8173 |
| track+34330 | 94000000000 | 10957073043 | `b199e17f54589de7ed8de54d688bffad` | `8e3b3619fd1d960e72b673a2223bee4f` | 23141 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| title | wait_frame | 29910000000 | 3406362056 | 0 |
| track | wait_frame | 59670000000 | 6925413826 | 29550 |
