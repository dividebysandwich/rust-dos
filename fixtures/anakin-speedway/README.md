# Star Wars: Anakin's Speedway, Tatooine driving

Use the original `ANAKIN_S_SPEEDWAY` CD, version 1.0, with a Typical
install at the default destination in built-in Windows 98 SE. Leave the
DirectX reinstall unchecked. Then extract the CD's unmodified DirectX 7
`DSOUND.VXD` from its `DirectX.cab` to `C:\WINDOWS\SYSTEM\DSOUND.VXD`:
`files.json` lists that file's hash, so the runner refuses an install
without it, and a file on the drive wins over the built-in Windows' own
`DSOUND.VXD`. Give the runner the installed C: as `game` and the ISO as
`disc`.

Run `driving.plan.json` with `--setup voodoo3`. It lets the intro play
to 30 s, clicks to enter Tatooine, dismisses the tutorial at 60 s,
selects speed 3 at 65 s and clicks the fuel gauge at 84 s. It uses
built-in Windows 98 SE, Voodoo3 software, Pentium II, 64 MB (the
Pentium II's default, as `voodoo3.conf` sets no `memsize`) and 120,000
cycles, starting at `1999-12-13 12:00:00`. The pod moves and the
on-screen timer reads 00:08 at 74 s and 00:28 at 94 s.

The clicks come at fixed emulated times, with no waits. A build that
reaches the title or Tatooine sooner or later sends them to another
screen, so look at the pictures before comparing anything else.

On `00cebe3105511fbcb7792756a5cf697e7a5b1c82`, the Win32 trace
from power-on to 94 s counts 8,873 `IDirectSoundBuffer_GetCurrentPosition`
calls, 386 `IDirectSoundBuffer_Lock` calls and 190
`IDirectSoundBuffer_SetPan` calls, including the trace's "more" lines.
The mixed audio peak at 94 s is 22,242 since the previous stop.

| Stop | PNG XXH3-128 |
|---|---|
| 74 s, driving | `f47b27b27c1fa6fbe044d0597f55c6e5` |
| 84 s, before refuel | `671c9c064334b868306f7a0000b9d3df` |
| 94 s, after refuel | `322863f3daf753ad9d0edd63faa68ff4` |
