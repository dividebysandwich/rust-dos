# Kye (1992)

The Windows 3.1 shareware release of Kye, version unknown, as its
archive unpacks: `KYE.EXE` with its levels and help.

## Setup

- `--arg game=DIR` is the unpacked folder, with `KYE.EXE` in it. It is
  C: in the machine, with an overlay, so a run changes nothing in it.

`files.json` checks `KYE.EXE`. The scene uses `win16.conf`: the
built-in Windows 98 SE on a 640x480 desktop, the default machine and
CPU. 20000 cycles, from 1995-04-11 12:34:56, as the shareware set of
#2282 ran.

## Scene: start

    python fixtures/run.py fixtures/kye/start.plan.json \
        --setup win16 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `KYE.EXE`, from `[autoexec]`, with no input.
- **What it shows:** the game's window with its first level, its
  objects moving, behind the shareware notice, at 3, 6, 10, 15 and
  20 s.
- **What it reaches:** the 16-bit `LoadBitmap` (3 calls), which goes to
  `LoadBitmapA` and the built-in GDI's `CreateDIBitmap`, 17
  `CreateCompatibleBitmap` and 1,851 `BitBlt` calls by 20 s.

## Results

On Windows with `d6bc4bae339354a426f13062d2b89395383a298f`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 3000 | 3000000050 | 2194912 | `8e8ce4f11df7921d599b03effa682ba5` | `97e81c130ae1a5c9ab04fac1577def93` |
| 6000 | 6000000050 | 2573212 | `02e2250dc9492b5dd0c475d6c0ce1d84` | `97e81c130ae1a5c9ab04fac1577def93` |
| 10000 | 10000000050 | 3085000 | `a8412700be0e5d5979856e69242b8176` | `97e81c130ae1a5c9ab04fac1577def93` |
| 15000 | 15000000050 | 3729279 | `370141e9757742ad72fb6892eac2565f` | `97e81c130ae1a5c9ab04fac1577def93` |
| 20000 | 20000000050 | 4364274 | `d4a9218649aa4e245c90b03264adfa9b` | `97e81c130ae1a5c9ab04fac1577def93` |
