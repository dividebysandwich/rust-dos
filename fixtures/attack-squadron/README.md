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

`toadforce-gl.conf` takes none of the game's fixes (`game_fixes=none`).
None is for 1.00B.

## Campaign save and load, version 1.01b

`campaign-load.plan.json` is the scene of the game fix
`attack-squadron-campaign-load` (#3600). Install the game as above, then
run Xicat's patch 1.01b, the last one (`jaspatch101b.exe`), in the
built-in Windows with that C: drive. It says that the new version is
v1.01B, and the title screen shows 1.01B. The files are in
`campaign-load.files.json`.

```sh
python fixtures/run.py fixtures/attack-squadron/campaign-load.plan.json \
    --setup campaign-fix --exe RUST_DOS --work OUTPUT_DIRECTORY \
    --name campaign-load --arg game=INSTALLED_C --arg disc=CUE
```

The plan starts the Fortress Europe campaign, saves it at the briefing of
its first mission, Little Friends, goes back to the list of campaigns and
loads the save. Then it clicks Fly, starts the engines, opens the
throttle, looks at the plane from behind and leaves the take-off to the
autopilot. At 150 s it aborts the mission, and the campaign goes on to
the debriefing and the next mission, Hamburg.

`campaign-fix.conf` is `toadforce-gl.conf` with the fix in its
`game_fixes` line, which a build from before the fix refuses. Setup
`toadforce-gl` plays the game as it shipped: the briefing after the load
(39 s) is blank, and Fly ends the game with a page fault at 0048E1FD,
reading 65742065. The later input then goes to the DOS prompt.

Results of setup `campaign-fix` on the fix's commit,
`e2df461b4f55e07534a4f16631b90541dfb8251b`, on Windows with the NVIDIA
OpenGL renderer. The picture hashes hold on that host only.

| Stop (emulated ms) | Instructions | Picture |
|---|---:|---|
| 10000 | 643408265 | none |
| 18000 | 1423971674 | `f2eaee76f2d0cfc7665ca279aa7c6af1` |
| 21000 | 1712565106 | none |
| 26000 | 2192920251 | `f9eebedcc54588ce425da4f70949b74e` |
| 28000 | 2375687492 | `bc81c92d297367badc4b11d9d3a47e78` |
| 32000 | 2757778083 | none |
| 35000 | 3034103057 | `4bec9467d8cebcb1e32b72d0a1cf131f` |
| 39000 | 3415124461 | `14ad058f38bbc7604b6fb5cb4c5f1b32` |
| 51000 | 4606853697 | `1fced99329bcfd5ead100a5ccccb12af` |
| 80000 | 7472240108 | `0df55a6594291d323ebdae7aae3c1547` |
| 104000 | 9848677230 | `84ebe217b067aaf8ee1228bfada6665e` |
| 114000 | 10839476271 | `cb951a07e811f50f963e341c049dd158` |
| 150000 | 14392780169 | `818edb1018d76c63bdbe93d2ce77e403` |
| 170000 | 16309071015 | `cb8ad03988402100e2e00182d883a8c9` |
| 178000 | 17073883641 | `1d3967dd6f5ef5378bb254698d1f5567` |

### The same on Windows 98 SE

`jasload.c` plays the same menus by itself on real Windows 98 SE and logs
the exception that ends the game, which runs as its debuggee. It also
reads whether the side and the mission that the campaign starts with are
the parser's placeholder for a name it didn't find.
`results-win98se-86box.txt` is its log from 86Box 6.0: the machine of
`tools/game_86box.py`'s preset `win98-voodoo3` with 256 MB
(`--set Machine.mem_size=262144`), 3dfx's driver 4.11.01.1151 and DirectX
8.0a, the installed and patched game copied to the same folder of its
disk, and the disc in the CD-ROM drive. Both names are found in the new
campaign and neither after the load, and the game ends with the same page
fault, at the same address, as in rust-dos without the fix.

```sh
i686-w64-mingw32-gcc-win32 -O1 -Wall -mwindows -s -o jasload.exe jasload.c
```

In the guest, `WIN.INI`'s `run=` line starts
`C:\JD\JASLOAD.EXE C:\JD\PLAN.TXT C:\JD\OUT.TXT`, where `PLAN.TXT` is
`jasload-script.txt`. Its waits are for a machine that runs at 60 to 80 %
of its speed.
