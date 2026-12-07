# 3D Astro Blaster (Win16, built-in Windows)

## Release and setup

The 1998 Galaxy Software release, a Delphi 1 program (`ASTBLAST.EXE`)
that plays its sound through `WAVEMIX.DLL` and its music as MIDI.
`files.json` has the XXH3-128 of `ASTBLAST.EXE`, `WAVEMIX.DLL`,
`GRAPHICS.DAT`, `SOUNDS.DAT`, three of its MIDI files and `CLASSIC.WCF`.

- `--arg game=DIR` is the installed folder, with the game in `ASTRO`,
  which is C: with an overlay.

`builtin.conf` runs it on the built-in Windows 98 SE at 8 bits per
pixel (`win32_depth=8`): at 16 bits the game opens with a Display
Warning that asks for 256 colours.

## Scene: title-options-play

    python fixtures/run.py fixtures/3d-astro-blaster/title-options-play.plan.json \
        --setup builtin --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** the title screen at 30 s, then the Music/Sound
  options (F7), the Preferences (F9) and the Game Type dialog of a new
  game (F2), with Enter for one player. The briefing is up at 48 s and
  wave 1 at 70 s. Then Ctrl (fire), Left (turn) and Up (thrust) are
  held, and the last stop, at 77 s, has the score and the shield
  message of the first seconds of play.
- **Setup:** `builtin.conf` on the `svga_voodoo3` machine, a Pentium II
  and 64 MB. 150000 cycles, from 1998-06-01 12:00:00.
- **What it reaches:** a Win16 NE program with iterated segments,
  Delphi's superclassed scroll bars (the volume sliders of Music/Sound),
  MMSYSTEM's interrupt-time `CALLBACK_FUNCTION` that WAVEMIX's mixing
  runs from, MIDI music, and WinG blits of the 3D playfield.
- **Limits:** the first seconds of one wave. The game writes its
  settings and high scores to `C:\WINDOWS\ASTBLAST.INI` only when it
  exits, which the scene doesn't reach.

### Results

Build: main at 592c43468, release build, run twice. The pictures,
instructions, named answers and audio peaks are the same at all nine
stops.

| Stop (ms) | Shot | Instructions |
|---|---|---|
| 30000 | title | 4327944602 |
| 33000 | music-sound | 4329740848 |
| 35000 | | 4594667377 |
| 38000 | preferences | 4596716513 |
| 40000 | | 4861658366 |
| 42000 | game-type | 4863294267 |
| 48000 | briefing | 5679548798 |
| 70000 | wave-1 | 8663868653 |
| 77000 | wave-1-play | 9598927078 |
