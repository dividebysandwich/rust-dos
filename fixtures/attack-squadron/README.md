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
(`D3DRENDERSTATE_ALPHABLENDENABLE`) set to `00000002` or `00000003`. The
windshield and the spinning propeller discs let the scene behind them
through, since #3602. Before it they were opaque (#3599).

## Reference results

These are from main at 406af278a on Windows with the NVIDIA OpenGL
renderer. The hashes are XXH3-128 of the picture's dimensions and decoded
RGB pixels.

| Stop (emulated ms) | Instructions | Picture | Draws | Primitives |
|---|---:|---|---:|---:|
| 10000 | 643408599 | `a95b8cc715471470c789dc5f332f71d8` | 0 | 0 |
| 18000 | 1424227758 | `1ae106e285250232dbb223e1bda44300` | 0 | 0 |
| 21000 | 1713554579 | `aff4bd2a5fc85f01c246116e73279a94` | 0 | 0 |
| 23000 | 1902223800 | `1295d2f2521e4b077a1b981d3cd45c11` | 0 | 0 |
| 65000 | 6037354797 | `9594166b0f6c3ff203beb0a5d973c07a` | 171537 | 485842 |
| 68000 | 6333582756 | `f20c3666e6a613d4412adef32516142b` | 209073 | 580258 |
| 83000 | 7816440449 | `b95bca46f9fd35122f693a2aaf4395ec` | 335149 | 1004670 |

Draws and primitives are the card's counts since power-on, from
`/api/status` under `video.toadforce.commands`. Between 65 s and 83 s
the card receives 163,612 draws and 518,828 primitives.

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
autopilot. Later it aborts the mission in flight, and the campaign goes on
to the debriefing and the next mission, Hamburg.

Each input waits for the screen it acts on. `loaded` is the end of the
game's function that loads a campaign (005CD0D9), and `flight` the first
time it writes the next waypoint over the picture (0048D989).

`campaign-fix.conf` is the takeoff's setup drawn in software, with the fix
in its `game_fixes` line, which a build from before the fix refuses.
`campaign-shipped.conf` takes none of the fixes and plays the game as it
shipped: the briefing after the load is blank, Fly ends the game with a
page fault at 0048E1FD, reading 65742065 (stop `loaded+13000`), and the
run ends incomplete at the wait `flight`, which is never met.

Results of setup `campaign-fix` on the fix's commit,
`e2df461b4f55e07534a4f16631b90541dfb8251b`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture |
|---|---:|---:|---|
| 10000 | 10000000000 | 643408265 | none |
| title+500 | 12700000000 | 903635701 | `f2eaee76f2d0cfc7665ca279aa7c6af1` |
| campaigns+500 | 14050000000 | 1034559841 | none |
| briefing+500 | 16400000000 | 1261689077 | `f9eebedcc54588ce425da4f70949b74e` |
| savedlg+500 | 17360000000 | 1346071706 | `bc81c92d297367badc4b11d9d3a47e78` |
| saved+500 | 20070000000 | 1605755907 | none |
| loaddlg+500 | 21310000000 | 1715581137 | `4bec9467d8cebcb1e32b72d0a1cf131f` |
| loaded+3000 | 25260000000 | 2091871532 | `14ad058f38bbc7604b6fb5cb4c5f1b32` |
| loaded+13000 | 35260000000 | 3085554826 | `1fced99329bcfd5ead100a5ccccb12af` |
| flight+5000 | 59630000000 | 5490928082 | `21a70011c032dfb76da3f32b451b2c29` |
| flight+29000 | 83630000000 | 7867619658 | `f2e0c579a6ed548549ace5217f87e2ee` |
| flight+39000 | 93630000000 | 8858382256 | `1e5790306b5558cde069ecdcdd03b580` |
| flight+75000 | 129630000000 | 12411670129 | `68a163cd15937536e52889af6e651212` |
| debriefing+500 | 136110000000 | 13047618636 | `cb8ad03988402100e2e00182d883a8c9` |
| hamburg+500 | 136900000000 | 13123004886 | `1d3967dd6f5ef5378bb254698d1f5567` |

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

In the guest, start it from Start > Run, with `jasload-script.txt` as
`PLAN.TXT`:

    C:\JD\JASLOAD.EXE C:\JD\PLAN.TXT C:\JD\OUT.TXT

`WIN.INI`'s `run=` line passes no arguments, and without them the program
ends without a log. In the recorded run, a small program on that line
started this command. The script's waits are for a machine that runs at 60
to 80 % of its speed.
