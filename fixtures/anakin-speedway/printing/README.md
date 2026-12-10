# Star Wars: Anakin's Speedway, printing

Use the original `ANAKIN_S_SPEEDWAY` CD, version 1.0, with a Typical
install at the default destination in built-in Windows 98 SE, made on
`00cebe3105511fbcb7792756a5cf697e7a5b1c82`. Leave DirectX
reinstallation unchecked. `files.json` checks the `REGISTRY.REG` that
setup wrote, as `../startup.files.json` does. Then extract the CD's
unmodified DirectX 7 `DSOUND.VXD` from its `DirectX.cab` to
`C:\WINDOWS\SYSTEM\DSOUND.VXD`, as `../driving/` does: builds without
the fix of #3532 stop at the game's DirectX 7 error without it, and a
file on the drive wins over the built-in Windows' own `DSOUND.VXD`.
Pass the installed C: as `game` and the original ISO as `disc`. The
runner overlays C: and mounts D: read-only.

Run `color.plan.json` and `bw.plan.json` with `--setup voodoo3-print`;
repeat `color.plan.json` with `--setup voodoo3-print-disabled` to remove
the printer. Each plan uses built-in Windows 98 SE, Voodoo3 software,
Pentium II, 64 MB and 120,000 cycles, starting at `1999-12-13 12:00:00`.
It enters Tatooine at 30 s, dismisses the tutorial at 60 s, opens the
print menu at 65 s and clicks the selected print style at 70 s. The
inputs come at fixed emulated times. Check the 70 s frame to confirm
that the print menu is visible.

On the main-side build `15f8786dd7d8aefd8ff34013533c4bead25ae1b6`,
neither choice produces a page. The trace shows the HKCC print list
lookup returning error 2. That build has the same executable inputs
as `2580568e1815a06e2f836105c4e065366fd3444a`.

On `5e984b68b5784bba98d5131281588e3bbd548f64`, each print style
produces one PNG in `capture/`. `DocumentPropertiesA` returns a
148-byte DEVMODE size and succeeds when asked to fill it. The game
creates a printer DC and completes its document through `EndDoc`.
Expected pages are 2550 by 3300 pixels. Hash the decoded bytes with
XXH3-128, in top-to-bottom row order with three bytes per pixel
(red, green, blue) and no header or alpha channel:

| Print style | Decoded RGB XXH3-128 |
|---|---|
| Color | `471515e69643b37b55b522d4a0ced391` |
| Black-and-white | `614469c247e19e81178017281ec97b04` |

With the disabled setup, the game stays on the track and no print
job starts on either build.

The frame hashes below come from `fixtures/compare.py --table`. All
stops land at their planned emulated time, and the named-answer hash
is `8b8d75e87ab0d66554054e2ea2be5153` throughout. All runs match at
the four stops before printing. At 77 s printing changes the phase
of the track animations.

| Stop (ms) | Instructions | Picture |
|---|---|---|
| 30000 | 3417161876 | `54d655f7011cc45f7f2a2bcbda464dee` |
| 60000 | 6964917736 | `9b1b4b1dca0da8bace19545bd1c657d7` |
| 65000 | 7553031511 | `2252f1518eecaa9a6c9ef80703259d9c` |
| 70000 | 8121559632 | `fa7ba7c72bc0750d75b00ca0d98b5cda` |

| Setup at 77000 ms | Instructions | Picture |
|---|---|---|
| Main, color | 8925671984 | `ca8a4ce86625890d3759f34cba6648db` |
| Main, black-and-white | 8925875037 | `12d7fcba0c9e639917e04fc00956428a` |
| Reviewed, color | 8918413901 | `754e6cd8a7ddd3f12ce7ecdbb3d4398e` |
| Reviewed, black-and-white | 8918865541 | `0d35531df23b364ecfa16539f77cb203` |
| Printer disabled, both builds | 8925671984 | `ca8a4ce86625890d3759f34cba6648db` |
