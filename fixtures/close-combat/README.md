# Close Combat (1996)

## Release and setup

The CD, installed with its own setup on the built-in Windows 98 SE.
The setup restarts Windows at its end, which needs #3873. `files.json`
has the XXH3-128 of `CC.EXE`, the install's `REGISTRY.REG` and
`SYSTEM.INI` (whose `[drivers32]` names the Indeo codecs the setup
installs), and the disc.

- `--arg game=DIR` is the installed C: drive's folder, with
  `Program Files`, `WINDOWS` and `REGISTRY.REG`. It is C: in the
  machine, with an overlay.
- `--arg disc=FILE` is the CUE sheet of the CD, which is D:.

`s3.conf`: the built-in Windows 98 SE, an S3 card, `pentium_ii`, 64 MB,
the 256-colour 800x600 desktop the game asks for, 150000 cycles, from
1996-12-01 12:00:00. `[autoexec]` starts `CC.EXE`.

## Scene: start-films

    python fixtures/run.py fixtures/close-combat/start-films.plan.json \
        --setup s3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** the game from power-on, with no input. Stops at 6,
  10, 16, 25, 40, 60 and 75 s.
- **What it reaches:** Atomic Games' logo and the intro film. MCIAVI
  plays each in a child window that the game puts "at 237 158 0 0"
  (#3885), and the title and the Command screen come after.
- **Limits:** no input.

### Results

Both builds carry #3878, without which the game stops at start with
"requires Indeo 4.1".

- 01f90a664 (#3878 alone): the logo and the intro play in a window of 0
  by 0 pixels, so the game's window is black at 10, 16, 25 and 40 s.
- a60f00347 (#3878 merged with #3886 at 80d753b6a): the logo shows at
  10 s, and the intro's footage at 16, 25 and 40 s, in a 320x240
  picture at (237, 158). Named answers and audio peaks are the same as
  01f90a664's at all seven stops.
