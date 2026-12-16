# Jane's Combat Simulations: F-15 1.02F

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
