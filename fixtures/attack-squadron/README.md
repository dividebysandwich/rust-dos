# Jane's Combat Simulations: Attack Squadron

The USA retail release shows 1.00B on its title screen. Run the
disc's `SETUP.EXE` in built-in Windows 98 SE with the default
destination. Skip the optional GameSpy Arcade setup and leave the
game's settings at their defaults.

Run `takeoff.plan.json` with setup `toadforce-gl`. Pass the installed C:
folder as `game` and the original CUE as `disc`. The runner mounts the
disc read-only on D: and puts writes to C: in a new overlay. The plan
uses a ToadForce with OpenGL, a Pentium III, 256 MB, a 32-bit desktop,
100000 cycles and a start time of `2002-03-26 12:00:00`. Its keys are
the game's default bindings in `data/bindings`: F2 hides the cockpit, F3
picks the chase view and E turns the engines on or off.

The plan enters Pilot Training's B-24D Takeoff Lesson. It captures the
stationary cockpit at 65 s, the forward view with the cockpit hidden at
68 s, and the running engines from the chase view at 83 s. The Win32 log
shows `DDRAW.IDirect3DDevice2_DrawIndexedPrimitive` and
`DDRAW.IDirect3DDevice2_SetRenderState` with state `0000001B`
(`D3DRENDERSTATE_ALPHABLENDENABLE`) set to `00000002` or `00000003`. On
the reference build, the windshield and spinning propeller discs are
opaque (see #3599).

## Reference results

These are from `b5290d4bf65a64a6bf4cb425b954d4b2a04335db` on Windows
with the NVIDIA OpenGL renderer. The hashes are XXH3-128 of the
picture's dimensions and decoded RGB pixels.

| Stop (emulated ms) | Instructions | Picture | Draws | Primitives |
|---|---:|---|---:|---:|
| 10000 | 643183101 | `4b0cfaccfe774c69f95630afe8a77c64` | 0 | 0 |
| 18000 | 1406417130 | `1ae106e285250232dbb223e1bda44300` | 0 | 0 |
| 21000 | 1695093036 | `aff4bd2a5fc85f01c246116e73279a94` | 0 | 0 |
| 23000 | 1883602816 | `1295d2f2521e4b077a1b981d3cd45c11` | 0 | 0 |
| 65000 | 6018046399 | `26505849fe1e27769cf2f5339899d35c` | 171537 | 485842 |
| 68000 | 6314279489 | `e5ba1a73d45d4dcd4e2b762d1bc1da2a` | 209027 | 580166 |
| 83000 | 7797112923 | `0d6321ed564b64c34c1ce1027a1b1602` | 335097 | 1004145 |

Draws and primitives are the card's counts since power-on, from
`/api/status` under `video.toadforce.commands`. Between 65 s and 83 s
the card receives 163,560 draws and 518,303 primitives.
