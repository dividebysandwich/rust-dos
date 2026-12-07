# Yendorian Tales Book I: The Tyrants of Thaine (DOS)

## Release and setup

The registered DOS release, run with its own batch file `SW.BAT`.
`files.json` has the XXH3-128 of `SW.BAT`, `REGISTER.EXE` and
`SBFMDRV.COM`.

- `--arg installed=DIR` is a folder with the game in `yendor3`, which
  is C: with an overlay.

## Scene: start

    python fixtures/run.py fixtures/yendorian-tales/start.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR

- **What it runs:** `SW.BAT` from `[autoexec]`, with no input. The
  batch file tests the Sound Blaster's variable with
  `IF "" == "%BLASTER%" GOTO RUNP`, loads `SBFMDRV`, and starts
  `REGISTER.EXE /B /W`, whose opening story is on the screen by 30 s.
  Stops at 3, 10, 20 and 30 s.
- **Setup:** `svga.conf`, the default machine and its Sound Blaster
  16, 64 MB. 30000 cycles, from 1997-06-01 12:00:00.
- **What it reaches:** COMMAND.COM's batch lines: `ECHO OFF`, `REM`s,
  `SET`, `IF` with quoted strings, a redirection to `NUL`, labels and
  `GOTO`s, and a program started with `%1` to `%6` empty. Each line goes
  through the shell's split of a command line into its name and the
  rest (`split_command`, logged as `[MAIN] Processing Command:`).
- **Limits:** nothing is pressed; the scene ends in the opening story.

### Results

Builds: main at a99974230, and #3340 at 34ec1c053, release builds. The
pictures, instructions and named answers are the same at all four
stops.

| Stop (ms) | Instructions |
|---|---|
| 3000 | 87349626 |
| 10000 | 223693705 |
| 20000 | 439041857 |
| 30000 | 738990089 |
