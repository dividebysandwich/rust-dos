# Chip's Challenge (1992)

Microsoft's Windows 3.1 version of Chip's Challenge, from the
Entertainment Pack, a Win16 program.

## Setup

- `--arg game=DIR` is the folder with `CHIPS.EXE`, `CHIPS.DAT` and
  `WEP4UTIL.DLL`, which `files.json` checks. It is C: in the machine,
  with an overlay, so a run changes nothing in it.

The scene uses `win16.conf`: the built-in Windows 98 SE on a 640x480
desktop of 256 colours, on an S3 Trio64. 20000 cycles, from 1995-04-11
12:34:56.

## Scene: lesson-1

    python fixtures/run.py fixtures/chips-challenge/lesson-1.plan.json \
        --setup win16 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `CHIPS.EXE`, from `[autoexec]`. It walks about in
  the first level with the arrow keys and takes a chip, pauses and goes
  on with F3, and starts a new game with F2.
- **What it shows:** the level with its title at 6 s, play at 8, 10 and
  12 s, "PAUSED" at 13 s, and the new game at 16 and 20 s.
- **What it reaches:** the 16-bit GetObject, once, for the 14-byte
  BITMAP of a bitmap.

## Results

On Windows with `3a47ddcf2594d03f3e4371c77cd499643ca3b512`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 6000 | 6000000000 | 118983085 | `0eaec96c22d15d8a769754f2ec5716fa` | `97e81c130ae1a5c9ab04fac1577def93` |
| 8000 | 8000000000 | 158819035 | `e541c0f79f028edb0d04b84f2bb0515e` | `97e81c130ae1a5c9ab04fac1577def93` |
| 10000 | 10000000000 | 198752173 | `2c521133723f4361416111b02fc1a984` | `97e81c130ae1a5c9ab04fac1577def93` |
| 12000 | 12000000000 | 238710180 | `d7af68a28fdbb29691bf838ffde5cc28` | `97e81c130ae1a5c9ab04fac1577def93` |
| 13000 | 13000000000 | 258704316 | `80bc6f8813c0cb06458f93318310a8bb` | `97e81c130ae1a5c9ab04fac1577def93` |
| 14000 | 14000000000 | 278579281 | none | `97e81c130ae1a5c9ab04fac1577def93` |
| 16000 | 16000000000 | 318438133 | `0eaec96c22d15d8a769754f2ec5716fa` | `97e81c130ae1a5c9ab04fac1577def93` |
| 20000 | 20000000000 | 398437038 | `0eaec96c22d15d8a769754f2ec5716fa` | `97e81c130ae1a5c9ab04fac1577def93` |
