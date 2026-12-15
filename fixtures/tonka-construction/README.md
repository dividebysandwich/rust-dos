# Tonka Construction (July 1996 CD)

The English Windows CD, as shipped, with no patches. The executable's
version is unknown. The plan plays the intro without input, through the
animation outside the trailer to the blank Time Card. It stops before
entering a name or opening the map.

## Setup

Use the built-in Windows 98 SE with the settings in `wing.conf`. The game
requires 256 colours. Mount an empty writable folder as C: and the CD
image as D:. Run `D:\SETUP.EXE`, keep the default installation folder
and the built-in WinG, and accept the bundled QuickTime setup and its
restart. Keep the installation before playing or saving a game.

- `game` is the root of that installed C: drive. The runner checks
  `WINDOWS/TONKA.INI`, checks that all ten save slots are empty and makes
  a writable copy. A saved game brings up the slot list instead of the
  blank Time Card.
- `disc` is the read-only ISO. The installed shortcut runs `TONKA.EXE`
  from the CD's `DATA` directory. The ISO hash covers that executable
  and the data it reads.

Use a Pentium II, Voodoo3, 800 by 600 at 8 bits and the US keyboard.
The plan fixes cycles at 112500 and starts at noon on 1 June 1999. From
the root of the repository, with an existing work folder, run

```sh
python fixtures/run.py fixtures/tonka-construction/intro.plan.json \
  --setup wing --exe "$EXE" --work "$WORK" --name intro \
  --arg game="$GAME" --arg disc="$DISC"
python fixtures/compare.py --table "$WORK/intro"
```

## Results

On Windows with `1ad5abebced46015c9d3a348d9f15167fd4bdf69`, the first
75 seconds of emulated time include two `WING32.WinGSetDIBColorTable`
calls, each returning 256 entries, and 443 `WING32.WinGBitBlt` calls.
In `emulator.log`, count each individual blit once (66) and add the
counts in its `xN more` lines (377). The blits include both a full
640 by 480 picture and smaller rectangles in the animation.

The named answers hash covers `video.scanout.bpp` (8 throughout the
samples) and `activity.frames_drawn` (444 at the last stop). The peak
measures the loudest sample since the previous stop or startup.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000003 | 559047397 | `e0ba0755148662eff569e3030db6b96c` | `7b6a2338a15ea8dd5f904f1e95e8f156` | 32199 |
| 15000 | 15000000003 | 1680078670 | `b14ef163e9b623b5cc10c6b14f525f41` | `cfe7170bb6160546d8cc584ad914b8d3` | 32768 |
| 25000 | 25000000003 | 2801296507 | `44be0dfbef45b68a39b65374e536e067` | `ad05780d4e60473301fc36862d258746` | 32768 |
| 35000 | 35000000003 | 3922713388 | `d8ea8f765c05eb2af431d153b94efa4a` | `24d494fcf9220d086663720b2909064f` | 32768 |
| 45000 | 45000000003 | 5044983189 | `d22edf103e6f3e8872af393caf711440` | `68955f8f3663b6b534b470ccbba5a692` | 32768 |
| 55000 | 55000000003 | 6164450651 | `dbbc0a8b0d28990351dd4669df7f6442` | `338bbe821b2867486a68cef8896e036a` | 32768 |
| 75000 | 75000000003 | 8410401793 | `7d8b87a2f6b7eec6e52f362c88616df2` | `0d10d140649e228d06c0b45429475071` | 32512 |
