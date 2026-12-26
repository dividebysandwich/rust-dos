# Grom (2002)

The CD release on two discs, installed on the built-in Windows 98 SE.
Its version is unknown; the files the scene depends on are in
`files.json`. `LAUNCH.EXE` is protected by SecuROM 4.84, whose DLL joins
the 16-bit `SIntf16.dll` (written to `C:\WINDOWS\SYSTEM` as it starts)
with flat thunks. The protection's check reads the disc's subchannel and
its DPM data (where the sectors lie on the disc), so the disc has to be
an image that keeps both.

## Setup

- `game`: the installed C: drive's folder, with `Program Files\Grom`
  and `WINDOWS` at its top. Mounted as C: with an overlay.
- `disc`: the second disc as an Alcohol 120% descriptor (`.mds`) that
  holds its DPM data, with the `.bin` it names and the `.sub` of its
  subchannel beside it, named as in `files.json`. Mounted as D:. With
  the first disc, the game asks for the second.

A plain BIN and CUE sheet of the same disc, with the same sectors but no
subchannel or DPM data, fails the protection's check: `GROM.EXE` then
ends with exit code 6 at about 30 s, with no window or message. The
plan that this folder had before used such an image.

## tutorial: from power-on to the first level's tutorial

`tutorial.plan.json` with `toadforce.conf` (ToadForce, drawn in software,
Pentium II, 128 MB, the built-in Windows 98 SE). The autoexec starts
`RUN\BIN\LAUNCH.EXE`, which starts `GROM.EXE`.

    python fixtures/run.py fixtures/grom/tutorial.plan.json --setup toadforce
      --exe EXE --work DIR --name NAME --arg game=C_FOLDER --arg disc=MDS

- **menu**: a wait for the return from the call of `mmioOpenA` at
  `0053E004`, the first sound file the game opens, which is the main
  menu's sound as the menu comes up under the pointer (at 50.3 s). 3 s
  later the shot `menu`, and a click on New game. The game then plays
  its film (`INTRO.AVI`, 102 s), with the shots `film` (+5 s) and
  `film-later` (+7 s) on its opening text.
- **level**: a wait for the return from the first indexed draw of
  `D3D_RD.DLL` (`1000736D`), the first frame of the first level (at
  163.0 s). The stops after it: `level` (+2 s, Grom and Petr talk,
  "Auto-saving"), `petr` (+15 s), `airship` (+60 s), `tutorial`
  (+100 s: the tutorial asks for a click on Grom's face, and the party
  can be moved). There the plan clicks Grom's face, at `grom-selected`
  (+103 s) a spot on the path, and at `walked` (+108 s) Grom has
  walked there.

Before #3851, the film ended at once, as its first frame couldn't be
read (#3844), and the level came at 60.8 s: `film` and `film-later`
were black.

On a Voodoo3, `GROM.EXE` stops before the menu, with the game's
assertion `screen.Init(64, 64)` failing: the game needs A8R8G8B8
textures, which the Voodoo3 doesn't have (#645). The plan has no
Voodoo3 setup for that reason.

Results of 0954f501b, #3851's branch (`compare.py --table`):

| Stop | Instructions | Picture |
|---|---|---|
| menu+3000 | 3,369,447,268 | `027669269ceec9c6f20ce15387287853` |
| menu+5000 | 3,447,310,571 | `c198b88cc94185beadf13030e7a1dd4d` |
| menu+7000 | 3,503,542,730 | `7121364d809081db971752cfe9d396db` |
| level+2000 | 7,145,255,096 | `bdf7a9e7e2bbf4f03e7ac197c103c144` |
| level+15000 | 8,431,473,975 | `5170e0eefa28c08b5a1f2711a4d292d4` |
| level+60000 | 12,802,866,493 | `51c536c7761bafe7b6b1e971ecd155d6` |
| level+100000 | 16,765,946,735 | `685b970661b0d79976ef53fd394c728c` |
| level+103000 | 17,063,624,789 | `b9bf87ddb3ad0f5f451b8678f639ad07` |
| level+108000 | 17,559,731,681 | `00464956dd45ce22579120d8ed857821` |

## film: the film after two flips in one frame

`film.plan.json` is the start of the scene above at 90000 cycles, with
the click on New game 2 s after `menu`, where main lost the film before
#5080. The game shows its film in the first of its two buffers. It flips
twice for each loading screen, and once more before the film if it counts
an odd number of flips by then. It counts a flip that DirectDraw refused
as made. Here the menu makes an odd number, and main refused three flips
of the 638: the second of each loading screen, and the last one before
the film. The second buffer stayed on the screen, and `film` was black.
With no flip refused it shows the opening text.

Whether the menu makes an odd number depends on the speed and on the
moment of the click. With an even one, as at the 100000 of
`tutorial.plan.json`, two flips were refused, which cancelled out.
