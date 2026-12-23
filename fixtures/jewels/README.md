# Jewels (1992)

The Windows 3.1 shareware release of Jewel Master (`JEWELS.EXE`),
version unknown, as its archive unpacks, with its sounds.

## Setup

- `--arg game=DIR` is the unpacked folder, with `JEWELS.EXE` in it. It
  is C: in the machine, with an overlay, so a run changes nothing in
  it.

`files.json` checks `JEWELS.EXE`. The scene uses `win16.conf`: the
built-in Windows 98 SE on a 640x480 desktop, the default machine and
CPU. 20000 cycles, from 1995-04-11 12:34:56, as the shareware set of
#2282 ran.

## Scene: start

    python fixtures/run.py fixtures/jewels/start.plan.json \
        --setup win16 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `JEWELS.EXE`, from `[autoexec]`, with no input.
- **What it shows:** the game's window, its temple, hand and statue
  pictures and its title in the well, the same at 3, 6, 10, 15 and
  20 s.
- **What it reaches:** the 16-bit `LoadBitmap` (48 calls), which goes
  to `LoadBitmapA` and the built-in GDI's `CreateDIBitmap`, before 3 s;
  one `CreateCompatibleBitmap` and 87 `BitBlt` calls by 20 s.

## Results

On Windows with `d6bc4bae339354a426f13062d2b89395383a298f`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 3000 | 3000000050 | 17874 | `daebd77b6ce4cfae72409c3f5376197d` | `97e81c130ae1a5c9ab04fac1577def93` |
| 6000 | 6000000050 | 24809 | `daebd77b6ce4cfae72409c3f5376197d` | `97e81c130ae1a5c9ab04fac1577def93` |
| 10000 | 10000000050 | 34050 | `daebd77b6ce4cfae72409c3f5376197d` | `97e81c130ae1a5c9ab04fac1577def93` |
| 15000 | 15000000050 | 45597 | `daebd77b6ce4cfae72409c3f5376197d` | `97e81c130ae1a5c9ab04fac1577def93` |
| 20000 | 20000000050 | 57144 | `daebd77b6ce4cfae72409c3f5376197d` | `97e81c130ae1a5c9ab04fac1577def93` |
