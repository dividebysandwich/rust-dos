# Wizardry Gold (1996)

Wizardry Gold (Crusaders of the Dark Savant for Windows), GOG's
release, unwrapped: the game's `WIZGOLD` folder taken out of GOG's
wrapper, run on the built-in Windows. Its version is unknown.

## Setup

- `--arg game=DIR` is the unwrapped folder, with `WIZGOLD\WIZARD.EXE`
  in it. It is C: in the machine, with an overlay, so a run changes
  nothing in it.

`files.json` checks `WIZARD.EXE`. The scene uses `game8.conf`: the
built-in Windows 98 SE with a 640x480 desktop of 8 bits a pixel, which
the game needs, and `pentium_ii`. 112500 cycles, from 1996-06-01
12:00:00.

## Scene: start

    python fixtures/run.py fixtures/wizardry-7-gold/start.plan.json \
        --setup game8 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `WIZARD.EXE`, from `[autoexec]`, with no input.
- **What it shows:** the opening and its credits over the title
  picture, at 10, 20, 30, 45 and 60 s.
- **What it reaches:** 104 `WING32.WinGBitBlt` calls by 60 s, which
  go through GDI's `BitBlt` to the 8-bit screen. No `SetDIBits`,
  `CreateDIBitmap` or `LoadBitmap` by then.

## Results

On Windows with `d6bc4bae339354a426f13062d2b89395383a298f`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 10000 | 10000000003 | 1103215058 | `68b9f6e4b943b7807613fa07af86c8a6` | `97e81c130ae1a5c9ab04fac1577def93` |
| 20000 | 20000000003 | 2209304982 | `e388b6b1e1e6848b3db846f3c969d32d` | `97e81c130ae1a5c9ab04fac1577def93` |
| 30000 | 30000000003 | 3317942386 | `58c22be3053b88b1c2311b54be9b714b` | `97e81c130ae1a5c9ab04fac1577def93` |
| 45000 | 45000000003 | 4993501176 | `be2aedd016eb9bfba992ec60c1f23d43` | `97e81c130ae1a5c9ab04fac1577def93` |
| 60000 | 60000000003 | 6655656887 | `81bb3bad104df6ca492cfceeed7be395` | `97e81c130ae1a5c9ab04fac1577def93` |
