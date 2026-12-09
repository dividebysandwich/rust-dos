# Jane's Combat Simulations: Attack Squadron

The USA retail release shows 1.00B on its title screen. Run the
disc's `SETUP.EXE` in built-in Windows 98 SE with the default
destination. Skip the optional GameSpy Arcade setup and leave the
game's settings at their defaults.

Run `takeoff.plan.json` with setup `toadforce-gl`. Pass the installed
C: folder as `game` and the original CUE as `disc`. The runner mounts
the disc read-only on D: and puts writes to C: in a new overlay.
The plan uses a ToadForce with OpenGL, a Pentium III, 256 MB, 100000
cycles and a start time of `2002-03-26 12:00:00`.

The plan enters Pilot Training's B-24D Takeoff Lesson. It captures
the stationary cockpit at 65 s, the forward view with the cockpit
hidden at 68 s, and the running engines from the chase view at 83 s.
The Win32 log shows `IDirect3DDevice2::DrawIndexedPrimitive` and
`SetRenderState` with `D3DRENDERSTATE_ALPHABLENDENABLE` set to 2 or 3.
On the reference build, the windshield and spinning propeller discs
are opaque (see #3599).

## Reference results

These are from `b5290d4bf65a64a6bf4cb425b954d4b2a04335db` on Windows
with the NVIDIA OpenGL renderer. The hashes are XXH3-128 of the
picture's dimensions and decoded RGB pixels.

| Stop (emulated ms) | Picture | ToadForce draws since power-on |
|---|---|---:|
| 10000 | `4b0cfaccfe774c69f95630afe8a77c64` | 0 |
| 18000 | `1ae106e285250232dbb223e1bda44300` | 0 |
| 21000 | `aff4bd2a5fc85f01c246116e73279a94` | 0 |
| 23000 | `1295d2f2521e4b077a1b981d3cd45c11` | 0 |
| 65000 | `26505849fe1e27769cf2f5339899d35c` | 171537 |
| 68000 | `e5ba1a73d45d4dcd4e2b762d1bc1da2a` | 209027 |
| 83000 | `0d6321ed564b64c34c1ce1027a1b1602` | 335097 |

Between 65 s and 83 s the card receives 163,560 draws and 518,303
primitives, as counted by `/api/status` under
`video.toadforce.commands`.
