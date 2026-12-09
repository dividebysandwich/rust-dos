# Star Wars: Anakin's Speedway, printing

Use the original `ANAKIN_S_SPEEDWAY` CD, version 1.0, with a Typical
install at the default destination in built-in Windows 98 SE. Leave
DirectX reinstallation unchecked. Extract the CD's unmodified DirectX 7
`DSOUND.VXD` from its `DirectX.cab` to `C:\WINDOWS\SYSTEM\DSOUND.VXD`
in the test install so either build starts. Pass the installed C: as
`game` and the original ISO as `disc`. The runner overlays C: and
mounts D: read-only.

Run `color.plan.json` and `bw.plan.json` with `--setup voodoo3-print`;
repeat `color.plan.json` with `--setup voodoo3-print-disabled` to remove
the printer. Each plan uses built-in Windows 98 SE, Voodoo3 software,
Pentium II, 64 MB and 120,000 cycles, starting at `1999-12-13 12:00:00`.
It enters Tatooine at 30 s, opens the print menu at 65 s and clicks the
selected print style at 70 s. The inputs come at fixed emulated times.
Check the 70 s frame to confirm that the print menu is visible.

On `5e984b68b5784bba98d5131281588e3bbd548f64`, each print style
produces one PNG in `capture/`. `DocumentPropertiesA` returns a
148-byte DEVMODE size and succeeds when asked to fill it. The game
creates a printer DC and completes its document through `EndDoc`.
Expected pages are 2550 by 3300 pixels. Hash the decoded RGB bytes
row by row with XXH3-128:

| Print style | Decoded RGB XXH3-128 |
|---|---|
| Color | `471515e69643b37b55b522d4a0ced391` |
| Black-and-white | `614469c247e19e81178017281ec97b04` |

With the disabled setup, the game stays on the track and no print
job starts.
