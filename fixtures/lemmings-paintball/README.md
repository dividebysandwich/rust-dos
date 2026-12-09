# Lemmings Paintball (Windows CD)

## Stock installer

This scene uses the unpatched disc containing Lemmings Paintball and
Lemmings for Windows 95. The edition number is not known. Use the CUE
and its companion BIN, identified by XXH3-128 in `files.json`.

```sh
python fixtures/run.py fixtures/lemmings-paintball/setup.plan.json \
    --setup s3 --exe RUST-DOS --work WORK --name NAME \
    --arg empty=EMPTY_C --arg disc=PAINTBALL.CUE
```

`EMPTY_C` is an empty directory supplied by the runner as C: with a
private overlay. The original CD is read-only on D:. The scene runs
`D:\LEMBALL\SETUP.EXE` directly from DOS. It uses built-in Windows 98 SE,
an S3 Trio, a Pentium II and 64 MB of memory, at 100000 cycles and a
fixed start time. It stops at 16 seconds and presses nothing. It checks
installer startup, not the rest of the wizard.

Read the three counts in the emulator log. The control build
`15f8786dd` has the same runtime source as main at `2580568e1`. Its
first LZCopy returns 28,672 and the second returns -4. The picture
shows setup initialization Error 104. At `a32f2ac94`, the calls
return 28,672 and 628,224. A third returns 23,216, and InstallShield
shows the welcome page.

| Build | Emulated time (ns) | Instructions | Picture (XXH3-128) |
| --- | ---: | ---: | --- |
| `15f8786dd` | 16000000010 | 49107 | `55de1c19388ea58d9ae0eeb3b14b310d` |
| `a32f2ac94` | 16000000000 | 1597435438 | `56b15fdac56cbc94c8015967a2a821a5` |

## Framed window to fullscreen

`framed-fullscreen.plan.json` starts the unpatched game on built-in
Windows 98 SE with an S3 adapter, an 800x600 16-bit desktop, 64 MB and a
Pentium II. It skips the intro, presses F4 at the title, and presses F4
again to return to the framed window.

Use the original retail CD CUE as `disc`. On an empty C: in built-in
Windows, install from `D:\LEMBALL\SETUP.EXE` to `C:\GAMES\LEMBALL`.
Give the installed C: drive as `game`. The runner mounts it with a
writable overlay and leaves the installation intact. The checks are
listed in `framed-fullscreen.files.json`.

On `57f00d887`, the first F4 leaves a black window on the 800x600
desktop. On `0fe376129`, the game draws the title in planar 320x240
VGA, which the emulator displays doubled to 640x480. The second F4
restores the 800x600 desktop and the visible framed title. The only
differences after returning are in a strip at the top of the desktop
where main showed corruption.

| Build | First F4, 38 s (XXH3-128) | Second F4, 42 s (XXH3-128) |
| --- | --- | --- |
| `57f00d887` | `21465b980fb86a42cb53c67378dcd20e` | `98211744f912cf3202739ff884ad5271` |
| `0fe376129` | `e4def1744a934c5d656e0c2e04157235` | `2b798adafc56711d14b22c71460d7f3d` |

The 640x480 desktop case in #3555 is still open. In that case the game
creates a popup, requests a 326x284 outer window at the switch and
rejects the resulting 326x265 client area before its VGA blit.
