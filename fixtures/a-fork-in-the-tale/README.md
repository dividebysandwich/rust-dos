# A Fork in the Tale

## Release and setup

The US release of 1997, for Windows, on four CDs, as a cue sheet and a
bin file each. The scene needs only the first. The game was installed
with the first disc's setup on the built-in Windows 98 SE, to the
default folder `C:\Program Files\A Fork in the Tale`, which writes the
game's registry keys to `REGISTRY.REG` at the root of C:. The game's
films are Indeo 3 (`IV32`) with MS ADPCM sound.

- `--arg game=DIR` is that install: the folder that was C: in the
  machine, with `Program Files`, `WINDOWS` and `REGISTRY.REG`. It is C:
  with an overlay, so a run changes nothing in it.
- `--arg disc=FILE` is the first disc's cue sheet, with its bin file
  next to it. It is D:, a CD drive. The films are on the disc.

`files.json` gives the XXH3-128 of `A Fork in the Tale.exe`, its
`cd1.spt` and `REGISTRY.REG`, and of the disc's cue sheet and bin file.
`s3virge.conf` starts the game by its 8.3 name, `AFORKI~1.EXE`.

The setups `s3virge-smooth` and `voodoo3-smooth` (`s3virge-smooth.conf`
and `voodoo3-smooth.conf`) are `s3virge` and `voodoo3` with
`windows_indeo3_dither=smooth`, which puts the films in 8 bits by error
diffusion in place of the codec's own dither. Their results aren't
given here: they show the setting's pictures beside the codec's.

## Scene: start

    python fixtures/run.py fixtures/a-fork-in-the-tale/start.plan.json --setup s3virge --exe RUST-DOS --work WORK --name NAME --arg game=DIR --arg disc=FILE

- **What it runs:** the game from power-on. Its main menu is on the
  screen from before 20 s. At 45 s a click on New Game starts the
  first scene: its films play with their sound, and the game's action
  icons and their names (Run, Funny) show over them by 65 s.
- **Setup:** `s3virge.conf`: the built-in Windows 98 SE, `pentium`, 32
  MB, the S3 ViRGE (checked at every stop). 100000 cycles, from
  1997-06-01 12:00:00. The named answer is `instructions`; each stop
  also saves the sound's peak.
- **What it reaches** (#1153, #3304):
  - `waveOutOpen` through the wave mapper with MS ADPCM, which the
    mapper converts to 16-bit PCM as each block is written.
  - The registry's `CDFS` key, which the game reads at its start.
  - Indeo 3's `ICM_DECOMPRESS_GET_FORMAT` size query and
    `ICM_DECOMPRESS_GET_PALETTE`, and its frames of 268 by 172 decoded
    into an 8-bit DIB of twice that size.
- **Limits:** the input is at a fixed time, with no wait. A change that
  moves the menu past 45 s would send the click to another screen. Some
  frames of the films fail to decode (#3317).

Results with #3304 at c6e8204ab:

| Stop (ms) | Instructions | Picture | Audio peak |
|---|---|---|---|
| 20000 | 216060230 | `38d631233169a3e6c79f276ef64874a1` | 383 |
| 45000 | 216117963 | `38d631233169a3e6c79f276ef64874a1` | 0 |
| 55000 | 1148085576 | `da90c7caaebbc5fa321e6e2e73f18e15` | 29789 |
| 65000 | 2098098784 | `27515a521c47e97b9a55a649cc134d46` | 30874 |
| 80000 | 3523118590 | `9c5ba4ed5cd80aab7b526cad349fbbdf` | 32768 |

Main at dbd336288, before #3304, stops at its start with a message box
("The specified format is not supported or cannot be translated"), the
same picture from 55 s on, and no sound.

Main at f4a989491 and #3847 at 80af5be06 run the same number of
instructions to every stop, with the same audio peaks. The pictures at
55, 65 and 80 s differ only in the film's 536 by 344 pixels: main takes
the nearest of the codec's colours, #3847 dithers as `ir32_32.dll` does.

## Scene: directx

    python fixtures/run.py fixtures/a-fork-in-the-tale/directx.plan.json --setup voodoo3 --exe RUST-DOS --work WORK --name NAME --arg game=DIR --arg disc=FILE

- **Setup:** `DIR` is a copy of the install whose `REGISTRY.REG` has
  the game's `"VideoMode"` set to `"directx"` in place of `"none"`, as
  the game's own options set it (`directx.files.json` has the hash).
  `voodoo3.conf`: the built-in Windows 98 SE, `svga_voodoo3`,
  `pentium_ii`, 64 MB. 150000 cycles, from 1997-10-01 12:00:00.
- **What it runs:** the game from power-on. At 12 and 13 s it clicks
  New Game, and the first scene's films play. Stops every 3 s from 15
  to 45 s save the picture.
- **What it reaches** (#1153): the films decoded with
  `ICM_DECOMPRESSEX` straight into an 8-bit DirectDraw surface, twice
  their size, with the palette the game built from
  `ICM_DECOMPRESS_GET_PALETTE`'s colours.
- **Limits:** the clicks come at fixed times, with no wait. Some frames
  fail to decode (#3317); from 39 s on they show as pale smears.

Main at c22963f72 and #3836 at 74ca4e81a run the same number of
instructions to every stop. On main the films are blobs of wrong
colours; on #3836 they have their colours, and about 60% of each
stop's pixels differ from main's.

Main at f4a989491 and #3847 at 80af5be06 run the same number of
instructions to every stop. Their pictures differ only in the film's
536 by 344 pixels, from 15 s on, and in the intro film's title at 12
s: main takes the nearest of the codec's colours, #3847 dithers as
`ir32_32.dll` does.
