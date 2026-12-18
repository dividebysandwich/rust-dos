# Fur Fighters (PC)

## Release and setup

The 2000 PC release by Bizarre Creations and Acclaim, from its CD,
which already holds Acclaim's last patch, 1.2 (`furfighters.exe` of
1,810,432 bytes). The CD's setup installed it on the emulator's
built-in Windows 98 SE, into
`C:\Program Files\Acclaim Entertainment\Fur Fighters`. `files.json`
has the XXH3-128 of `furfighters.exe`, of `Mss32.dll`, which plays its
sound, and of the CD image.

- `--arg game=DIR` is that C: drive. The run puts an overlay on it.
- `--arg disc=FILE` is the CD image, which is D:. The game needs it.

## Scene: level-start

    python fixtures/run.py fixtures/fur-fighters/level-start.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `FURFIGHTERS.EXE` from `[autoexec]`. At 10 s the
  game's "Change device" box is up (Direct3D HAL, 640x480x16), and
  Enter takes it; the plan then waits for the 640x480 mode (`game`).
  At `game`+30 s the title is up and Enter goes to the front end. Enter
  at +45 s, +49 s and +53 s picks Start New Game and the first empty
  slot, and t, e, s, t (one key at a time, from +57 s) name it. Enter at
  +61 s, and Enter at +69 s at Select Character starts the first level
  with Roofus. The level loads until about +85 s, its opening cutscene
  follows, and Esc at +125 s skips it. The game then loads again, and
  from about +160 s the level is up, with General Bristol's welcome on
  the screen at the last stop, `play`, at +200 s.
- **Setup:** `voodoo3.conf`: the built-in Windows 98 SE, a Voodoo3
  drawn in software, `pentium_ii`, 128 MB, the installed drive as C:
  with an overlay, and the CD as D:. 200000 cycles, from 2000-11-01
  12:00:00. The plan has no ToadForce setup: on the ToadForce drawn in
  software the game's logos and loads take longer in emulated time, so
  the input at these times lands on other screens.
- **What it reaches:** the game's front end and the change from it to
  a level, which runs the game fix `fur-fighters-level-effects`
  (#4506): rust-dos's log says the game was patched, and the patched
  pool reset runs the game's own free-all of its effect list. In live
  runs a build without the fix quits to the desktop at the end of the
  level's load most times, as the game does on a real PC with a Sound
  Blaster; in this deterministic run main gets through, so the scene
  shows that the fix runs and changes nothing else, and it doesn't
  show the quit. Direct3D on the card's HAL in the front end and the
  level, DirectInput keys, and Miles Sound System's DirectSound output.
- **Limits:** the level isn't played, and nothing is saved or loaded.

### Results

Builds: main at ffd340017 and the branch of #4540 at 109b8ca05, release
builds, setup `voodoo3`. Both reach the level, and their pictures are
the same at all 17 shots. Every stop from `menu` on has 21 to 35
more instructions on the branch: the free-all that the fix adds to the
game's pool reset, which the front end runs too.
