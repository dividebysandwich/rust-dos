# Castle of the Winds 1 (1993)

The Windows 3.1 shareware release of Castle of the Winds, Part One,
version 1.1A (the version its notice gives), as its archive unpacks.

## Setup

- `--arg game=DIR` is the unpacked folder, with `CASTLE1.EXE` and its
  `COMMDLG.DLL` in it. It is C: in the machine, with an overlay, so a
  run changes nothing in it.

`files.json` checks `CASTLE1.EXE`. The scene uses `win16.conf`: the
built-in Windows 98 SE on a 640x480 desktop, the default machine and
CPU. 20000 cycles, from 1995-04-11 12:34:56, as the shareware set of
#2282 ran.

## Scene: start

    python fixtures/run.py fixtures/castle-of-the-winds-1/start.plan.json \
        --setup win16 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `CASTLE1.EXE`, from `[autoexec]`. At 4 s it clicks
  OK on the shareware notice.
- **What it shows:** the notice at 3 s, then the title screen with its
  three buttons at 6, 10, 15 and 20 s.
- **What it reaches:** the 16-bit `LoadBitmap` (62 calls), which goes
  to `LoadBitmapA` and the built-in GDI's `CreateDIBitmap`, two
  `CreateCompatibleBitmap` and 2,899 `BitBlt` calls by 20 s.

## Results

On Windows with `d6bc4bae339354a426f13062d2b89395383a298f`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 3000 | 3000000050 | 17294 | `91dfa4d979aa3abc263d7ff12f472350` | `97e81c130ae1a5c9ab04fac1577def93` |
| 4000 | 4000000050 | 19600 | none | `97e81c130ae1a5c9ab04fac1577def93` |
| 6000 | 6000000050 | 212589 | `dd011786b60ff48417837512d2aa94de` | `97e81c130ae1a5c9ab04fac1577def93` |
| 10000 | 10000000050 | 221830 | `dd011786b60ff48417837512d2aa94de` | `97e81c130ae1a5c9ab04fac1577def93` |
| 15000 | 15000000050 | 233377 | `dd011786b60ff48417837512d2aa94de` | `97e81c130ae1a5c9ab04fac1577def93` |
| 20000 | 20000000050 | 244924 | `dd011786b60ff48417837512d2aa94de` | `97e81c130ae1a5c9ab04fac1577def93` |
