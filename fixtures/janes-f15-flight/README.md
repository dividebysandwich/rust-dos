# Jane's Combat Simulations: F-15

## Takeoff, version 1.02F

Use the stock retail 1.02F disc with volume label `F15_V102_F`. Run
the disc's SETUP.EXE under built-in Windows 98 SE on a blank C: drive.
Select Casual and Express, allow the desktop shortcut, advance past
the separate DirectX 5 installer using Next, then choose Finish and
dismiss the final notice. Wait for DOS before using the installed C:
as input. The fixture uses the stock `JANES/F15/F15.EXE`, the default
game settings and the registry that setup wrote. It creates its own C:
overlay and mounts the disc descriptor read-only. Keep its data file
beside the descriptor.

The scene starts at power-on, skips the intro, selects Train and the
default Takeoff lesson, opens its briefing and enters the cockpit.
The configuration is built-in Windows 98 SE at 800×600, a Pentium II
with 128 MB and a software Voodoo3, at 100,000 fixed cycles.

```sh
python fixtures/run.py fixtures/janes-f15-flight/takeoff.plan.json --setup builtin \
    --exe RUST_DOS --work OUTPUT_DIRECTORY --name takeoff \
    --arg install=INSTALLED_C --arg disc=DISC_DESCRIPTOR
```

Frame waits confirm the main menu, training menu, briefing and both
cockpit views. At the 10- and 20-second stops after the side view first
appears, the Voodoo3 output is active. Between those stops, the Voodoo3
draws 176,570 triangles and makes 38,006,536 bus writes on main at
`c089430eab251d4586f99391cd877ff05a02ff43`. The Win32 log shows
`grDrawPoint`, `grDrawLine` and `grTexDownloadTablePartial`. Setup
completed on `55a78b5d741b5258259554f321eb769410057bad` with the
installer fix from #4300. Campaign and single-mission exit are outside
this scene.

| Stop | Emulated time (ns) | Instructions | Picture |
|---|---|---|---|
| Forward cockpit +10 s | 82050000000 | 8098300849 | `baac707a5010f9eaceb445a645443ccf` |
| Side cockpit +10 s | 92230000000 | 9115419685 | `dabf71e2ac86c9f36140ea0b6cd26c17` |
| Side cockpit +20 s | 102230000000 | 10114762669 | `dabf71e2ac86c9f36140ea0b6cd26c17` |

## Instant action without a joystick, version 1.17F

`instant-action.plan.json` flies the game's Instant Action with no
joystick connected and touches nothing in flight. It is the scene of the
game fix `janes-f15-stick-without-joystick` (#5678). Install the game
from the same disc, but select Casual, Custom and Large in its setup,
without the DirectX installer. Then update it with Jane's own patch
1.17F, the last one, whose `Patch.txt` says that it holds the earlier
1.12F. The files are in `instant-action.files.json`.

```sh
python fixtures/run.py fixtures/janes-f15-flight/instant-action.plan.json \
    --setup stick-fix --exe RUST_DOS --work OUTPUT_DIRECTORY \
    --name instant-action --arg install=INSTALLED_C --arg disc=DISC_DESCRIPTOR
```

`stick-fix.conf` is the takeoff's `builtin.conf` with the fix in its
`game_fixes` line. `builtin.conf` takes none of the game's fixes, so
`--setup builtin` plays the game as it shipped. A build from before the
fix refuses the line of `stick-fix.conf`, but takes that of
`builtin.conf`.

Frame waits confirm the main menu and the Instant Action screen. The
stops at 25, 30, 35 and 50 s after that screen are in flight. Each also
reads the game's stick state, 36 bytes at 00A21168: six axes, two dwords
for the buttons and the hat.

Without the fix (setup `builtin`), on main at
`0a485e4eb979d99c51fa683b509a808bf3834043`, the stick state is all zeros
at each stop, and the plane has rolled over:

| Stop | Emulated time (ns) | Instructions | Picture | Plane |
|---|---|---|---|---|
| Instant Action screen +25 s | 60205670980 | 4738673010 | `115ac66bd37b7d52a7f6a7ac3b40bf11` | upside down |
| Instant Action screen +30 s | 65180000000 | 4954608094 | `0122f2f76e4e093f70052f49efabe01d` | on its side |
| Instant Action screen +35 s | 70180000000 | 5193640937 | `c709ae030257b420f759c66b1465ee0c` | upside down |
| Instant Action screen +50 s | 85180000000 | 5868364055 | `9d48bde24af2bdbfced15ee9877d58c3` | upside down |

A build with the fix gives the same with setup `builtin`. With setup
`stick-fix` the six axes are 8000h and the hat is FFFFh at each stop, and
the plane flies on level:

| Stop | Emulated time (ns) | Instructions | Picture | Plane |
|---|---|---|---|---|
| Instant Action screen +25 s | 60180000000 | 4946901117 | `55ad9f52b2bd06e0ad8fb847c4cf7183` | level |
| Instant Action screen +30 s | 65180000000 | 5217189954 | `d303c394635929b9a755bca4e99b903a` | level |
| Instant Action screen +35 s | 70180000000 | 5504739497 | `7a33b94f003f4707771da259cd2b2686` | level |
| Instant Action screen +50 s | 85180000000 | 6326888120 | `ff1d905a4812427254955d249f3d80d9` | level |

The hat shows with Shift+F8, the chase view, which the plan doesn't
press. Without the fix the view goes back to the cockpit when Shift is
let go. With it the chase view stays.

Windows 98 SE in 86Box 6.0 (Pentium II 350, Voodoo 3 3000, 3dfx's driver
4.11.01.1151, DirectX 6.1, no joystick) shows the same as without the
fix. joyGetNumDevs gives 16, and joyGetPos and joyGetPosEx give 165
(JOYERR_PARMS) for the ids 0 to 2. In flight, the 48 bytes at 00A21160
are zeros, and the plane rolls over by itself.
