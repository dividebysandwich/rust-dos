# Kawasaki Jet Ski Watercraft

Encore Software English retail CD, release 1.0, disc label ENCORE.
The BIN/CUE has one data track and nine audio tracks. The fixture takes
the CUE and its track file and a drive C folder from a clean install,
before the first game launch.

1. Mount the CD under built-in Windows 98 SE and start `LAUNCHER.EXE`.
2. Select Install, accept the license and the default destination, and
   finish the standard Wise installation. Keep the resulting registry
   alongside the installed files. `files.json` doesn't list it, since
   another installation's can differ.
3. Give `fixtures/run.py` the installed drive C folder and the CUE.
   Its C: overlay keeps the installed folder intact.

```sh
python fixtures/run.py fixtures/kawasaki-jet-ski/d3d-race.plan.json \
  --setup voodoo3 --exe RUST_DOS --work RESULTS --name kawasaki \
  --arg installed=INSTALL --arg disc=DISC.cue
```

The plan starts from power-on under built-in Windows 98 SE, Voodoo3,
Pentium II, 128 MB and 60,000 fixed cycles. It opens the CD launcher,
accepts Direct3D, continues from the scrolling notice to Bermuda Depths,
and accelerates through the opening of the race. The run's window
has no OpenGL, so the Voodoo3 draws in software. It covers the startup mode query and
opening race. The final stop is during the opening lap.

The launcher and renderer selection waits use their stable frame hashes.
The later waits follow the release's guest code at the notice's keyboard
poll, menu cursor recentering and race CD playback. The installed EXE
hash identifies the addresses used by those waits.

In `c0a480b40b797dd6dcec3bd8985be846c580b4a1`, the game makes one
`IDirectDraw4::GetDisplayMode` query with a 108-byte description
(#4336, #4339). The Win32 log shows success, then
`IDirect3DDevice2_DrawPrimitive` and `Surface_Flip` calls. The
`activity.flips` counter adds 12 between six and twelve emulated
seconds after race music starts, reaching 521 from power-on. The
merge build and the separately built reviewed head of #4339 match at
every stop. Earlier main from before #4339 exits at renderer startup.

The tables are from main at 406af278a. The pictures differ from those of
#4339's time, and the run's events are the same: the desktop's colors are
the 16-bit ones of Windows 98 SE (#5096), and OK has the default button's
frame as it has the focus (#5177). The 3D pictures differ by at most 25 of
255 from those of 8425db521, which fits the card's dither of #5439. No
build on both sides of that change was compared.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000000 | 59605129 | none | `c719daf1000aa1d609f023a81c6fb062` | 0 |
| launcher+500 | 1510000000 | 90204724 | `e8823fda1985558b225886fa59ef44cc` | `c85e6dda3d09f854e8158a2b1351e4a4` | 0 |
| renderer+500 | 2130000016 | 96839685 | `f0512739ec9c0c8cd98ac4ff560495da` | `90a0228a59783b20f6591811c157d5aa` | 0 |
| fullscreen+1500 | 3750000016 | 97032170 | `b51a10493295171c22c46cedc2200d9a` | `f0b79b48eb9d952ce8e831255c4b8ca2` | 11855 |
| notice-input+8000 | 70510000000 | 3180860845 | `d48cb6f81a330fb665400f33271dd8a2` | `97391d7dc85dacd6c4f8de531fdb200e` | 32768 |
| menu-cursor+3500 | 76560000000 | 3542342361 | `b259c266d8f3ec99fc3de900b9b7676b` | `08968cb6956645ae305b21f850733342` | 22001 |
| race-music+6000 | 88830000000 | 4263232171 | `b80fa6b4101a7ee1dc1501492e628eab` | `a4e02f5af5ae1b5ee1c679146e3d3e92` | 32768 |
| race-music+12000 | 94830000000 | 4621713927 | `7455599ff77add9a462c87566127b6d3` | `d27a74c2b98db57afccf90889f7c0304` | 29501 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| launcher | wait_frame | 1010000000 | 60205129 | 0 |
| renderer | wait_frame | 1630000016 | 96838532 | 10 |
| fullscreen | wait_mode | 2250000000 | 97000052 | 9 |
| notice-input | wait_address | 62510000000 | 2700890674 | 58749 |
| menu-cursor | wait_address | 73060000000 | 3332380091 | 2470 |
| race-music | wait_address | 82830000000 | 3904612691 | 6190 |
