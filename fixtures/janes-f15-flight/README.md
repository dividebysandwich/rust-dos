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


On main at `c089430eab251d4586f99391cd877ff05a02ff43`, the Voodoo3
draws 354,675 triangles and makes 75,845,288 bus writes between 110
and 130 emulated seconds. The Win32 log shows `grDrawPoint`,
`grDrawLine` and `grTexDownloadTablePartial`. Setup was completed on
`55a78b5d741b5258259554f321eb769410057bad` with the installer fix
from #4300. The replay ends in the lesson after changing to the side
cockpit view. Campaign and single-mission exit are outside this scene.

| Stop (ms) | View | Instructions | Picture |
|---|---|---|---|
| 110000 | Forward cockpit | 10886919588 | `baac707a5010f9eaceb445a645443ccf` |
| 120000 | Side cockpit | 11886048624 | `dabf71e2ac86c9f36140ea0b6cd26c17` |
| 130000 | Side cockpit | 12885391554 | `dabf71e2ac86c9f36140ea0b6cd26c17` |
