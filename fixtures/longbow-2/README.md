# Jane's Longbow 2 2.07F

Install Longbow 2 from its stock 2.07F discs with the in-game installer
under built-in Windows 98 SE. Choose Casual and Express, and decline
the separate DirectX runtime installer. The installed C: drive keeps
the registry written by setup. It has `JANES/LONGBOW2/LB2.EXE`. Supply
the first disc as a read-only ISO. The replay gives the installed C:
drive its own overlay.

The startup scene starts the installed game at power-on and observes
it after 4 and 10 seconds on a Pentium II with 128 MB and a software
Voodoo3. It uses built-in Windows 98 SE at 800×600 and 100,000 fixed
cycles. Launch it with the fixture runner:

```sh
python fixtures/run.py fixtures/longbow-2/start.plan.json --setup builtin \
    --exe RUST_DOS --work OUTPUT_DIRECTORY --name startup \
    --arg install=INSTALLED_C --arg disc1=DISC_1_ISO
```

On main at `c089430eab251d4586f99391cd877ff05a02ff43`, the game exits
with code FF when it calls KERNEL32.GetConsoleTitleA, and both stops
show the DOS prompt.

| Stop (ms) | Emulated time (ns) | Instructions | Picture |
|---|---|---|---|
| 4000 | 4000000010 | 214667 | `4d48a3d7679a42fe0172e6331a6997d4` |
| 10000 | 10000000010 | 222083 | `4d48a3d7679a42fe0172e6331a6997d4` |

On reviewed build `66bcc93a547c559341cccf1af0d41843f3ea256e`, Longbow 2
continues past GetConsoleTitleA and displays its intro at 640x480.
The shell stays inactive at both stops.

| Stop (ms) | Emulated time (ns) | Instructions | Picture |
|---|---|---|---|
| 4000 | 4000000000 | 396793237 | `ac753ffb57061a8685701257d0d515d0` |
| 10000 | 10000000000 | 994118051 | `809d6267300cc8139ce68ba8c0a9876e` |

## Instant Action

This scene needs the console title support from #4298. It uses the same
stock install, first disc and setup as the startup scene. It skips the
intro, dismisses the welcome message, opens Instant Action directly
from the base, and switches from cockpit to chase view.

```sh
python fixtures/run.py fixtures/longbow-2/instant-action.plan.json --setup builtin \
    --exe RUST_DOS --work OUTPUT_DIRECTORY --name instant-action \
    --arg install=INSTALLED_C --arg disc1=DISC_1_ISO
```

On the reviewed build at `66bcc93a`, the Voodoo3 draws 638,074
triangles and makes 428,869 bus writes from 55 to 75 emulated seconds
at 100,000 fixed cycles. Look for `GLIDE2X._grDrawPolygonVertexList`,
`GLIDE2X._grDrawLine` and `GLIDE2X._grFogTable` in the Win32 log.

| Stop (ms) | View | Picture |
|---|---|---|
| 55000 | Cockpit | `2beb613fd973da33e8d757f64cbac332` |
| 65000 | Chase | `5e1b0fa10711dc06fe018b2330fcd658` |
| 75000 | Chase | `9b78321c14bb3e849211ef44574d3639` |
