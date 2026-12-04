# Ultima VII Part Two: Serpent Isle (GOG)

## Release and setup

The release is GOG's "Ultima 7 - Serpent Isle + The Silver Seed" (game
id 1207662633), without GOG's DOSBox and support files. `files.json` has
the XXH3-128 of the game's programs and settings, and of everything in
`STATIC`. It leaves out `GAMEDAT`, and whether the intro and the menu
depend on that folder isn't known.

`SERPENT.CFG` holds the sound settings, so it can be different in
another install, and the run is then refused. GOG's file sets the music
to a Sound Blaster's FM chip at 388, and the digital sound to port 220,
IRQ 7 and DMA 1.

- `--arg game=DIR` is the game's folder, which is C: in the machine.

## Scene: start

    python fixtures/run.py fixtures/serpent-isle/start.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `SERPENT.COM`, whose only input is Esc at 50 s. The
  stops are from 10 to 70 s.
- **Setup:** `voodoo3.conf`, which turns on the built-in Windows 98 SE
  though the game is a DOS program, with a Voodoo3 drawn in software
  (checked at every stop), 16 MB, no EMS, and an SB16 and a GUS. The
  game's folder is C: with an overlay. 14000 cycles, from 1995-04-11
  12:34:56.
- **What it reaches:** DOS loading EXE files with the built-in Windows
  on. `MAINMENU.EXE`, `INTRO.EXE` and `MAINMENU.EXE` again are started
  in this order, going by the emulator's log (`EXEC AH=4B`, `AL=00`).
  EXEC loads each with `load_child`, which calls `win32::prepare` for
  every file that starts with `MZ`. `prepare` logs nothing for them.
  Both files are plain DOS EXE files. The named answer `program` is
  `INTRO.EXE` from 10 to 50 s and `MAINMENU.EXE` at 60 and 70 s.
- **Limits:** no Windows program starts, and neither EXE file has a
  Windows or OS/2 part. The game itself (`SI.EXE`) isn't started.

### Results

Build: main at bed989ed, going by the commit that is built into the
program. The log saved with the build shows all 22 of the workspace's
packages compiled from one checkout, and none reused. Two runs gave the
same results, with the runner at 51554a18, which sets
`RUST_DOS_VOODOO_THREADS` to `0`. The pictures show the intro at 10, 30
and 45 s, and the menu at 60 and 70 s.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 10000 | 10000002535 | 108887832 | `5232086482a352775795f9053cfb182c` | `869185eeada5b7d29949214d51e5c3ec` |
| 30000 | 30000000035 | 355329778 | `e4977922ff4809336a9cb3cbc8e5b234` | `869185eeada5b7d29949214d51e5c3ec` |
| 45000 | 45000000035 | 551372015 | `c945b85cbf0d7a7b40c40a181b879835` | `869185eeada5b7d29949214d51e5c3ec` |
| 50000 | 50000000035 | 617339772 | none | `869185eeada5b7d29949214d51e5c3ec` |
| 60000 | 60000000035 | 721177461 | `c561fcda74ebb47325543ece43c76d6d` | `15129d96a11bb3c00b2da9b7ac7f48ac` |
| 70000 | 70000000035 | 820590958 | `c561fcda74ebb47325543ece43c76d6d` | `15129d96a11bb3c00b2da9b7ac7f48ac` |

Build: #2894 at b939a63e, which charges the accesses to video memory at
the card's bus speed (#2885), going by the commit that is built into the
program, with its `cargo -v` log checked by `tools/build_origin.py`. The
Voodoo3's writes in mode 13h take its bus time, so the same emulated
time holds about 4% fewer instructions. At 45 s the intro's face shows
another frame of its animation; the other pictures and all named answers
are the same, and Esc reaches the program at 50.08 s on both builds.
Main at 4fb6dfc2 gave the results of bed989ed above.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 10000 | 10000001821 | 106918694 | `5232086482a352775795f9053cfb182c` | `869185eeada5b7d29949214d51e5c3ec` |
| 30000 | 30000000035 | 349441562 | `e4977922ff4809336a9cb3cbc8e5b234` | `869185eeada5b7d29949214d51e5c3ec` |
| 45000 | 45000000035 | 541285329 | `cd85e88d71879bcdb43bdf6b387073b7` | `869185eeada5b7d29949214d51e5c3ec` |
| 50000 | 50000000035 | 605909170 | none | `869185eeada5b7d29949214d51e5c3ec` |
| 60000 | 60000003607 | 704031084 | `c561fcda74ebb47325543ece43c76d6d` | `15129d96a11bb3c00b2da9b7ac7f48ac` |
| 70000 | 70000000464 | 789035571 | `c561fcda74ebb47325543ece43c76d6d` | `15129d96a11bb3c00b2da9b7ac7f48ac` |
