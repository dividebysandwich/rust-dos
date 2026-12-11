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

`tutorial.plan.json` with `toadforce.conf` (ToadForce, drawn in software
in the deterministic run, Pentium II, 128 MB, the built-in Windows 98
SE). The autoexec starts `RUN\BIN\LAUNCH.EXE`, which starts `GROM.EXE`.

    python fixtures/run.py fixtures/grom/tutorial.plan.json --setup toadforce
      --exe EXE --work DIR --name NAME --arg game=C_FOLDER --arg disc=MDS

- **menu**: a wait for the return from the call of `mmioOpenA` at
  `0053E004`, the first sound file the game opens, which is the main
  menu's sound as the menu comes up under the pointer (at 50.3 s on
  eea69e45d). 3 s later the shot `menu`, and a click on New game.
- **level**: a wait for the return from the first indexed draw of
  `D3D_RD.DLL` (`1000736D`), the first frame of the first level (at
  60.8 s). The stops after it: `level` (+2 s, Grom and Petr talk,
  "Auto-saving"), `petr` (+15 s), `airship` (+60 s), `tutorial`
  (+100 s: the tutorial asks for a click on Grom's face, and the party
  can be moved). There the plan clicks Grom's face, at `grom-selected`
  (+103 s) a spot on the path, and at `walked` (+108 s) Grom has
  walked there.

The film that the game plays after New game (an AVI file) ends at once,
since its first frame can't be read (#3844). The plan doesn't depend on
it: the wait for the level runs to 140 s after the click, and the stops
after it to 200 s after power-on, so a film that plays still leaves
time to reach the level.

On a Voodoo3, `GROM.EXE` stops before the menu, with the game's
assertion `screen.Init(64, 64)` failing: the game needs A8R8G8B8
textures, which the Voodoo3 doesn't have (#645). The plan has no
Voodoo3 setup for that reason.

Results of main eea69e45d (`compare.py --table`):

| Stop | Instructions | Picture |
|---|---|---|
| menu+3000 | 3,369,447,268 | `027669269ceec9c6f20ce15387287853` |
| level+2000 | 4,272,306,717 | `5cb9769234c16ffb81972b2216e1102f` |
| level+15000 | 5,558,520,603 | `6e2bea7d325cc9df2c3f89e81d750af5` |
| level+60000 | 9,934,805,081 | `23ee679b2016872c1dbda3032448748c` |
| level+100000 | 13,898,055,095 | `bb0fa9b89790106eb3fdfb56e4b0fcf2` |
| level+103000 | 14,195,738,533 | `20b38d9d69739d8f76943c5ea8aa183f` |
| level+108000 | 14,691,796,087 | `4d462b70daa1f45afebfc67ea9a265da` |
