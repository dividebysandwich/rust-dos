# Shadowgate (1992)

The Windows 3.1 release of Shadowgate, version unknown, installed: its
`SHADOW` folder with `SHADOW.EXE`.

## Setup

- `--arg game=DIR` is the installed folder, with `SHADOW\SHADOW.EXE` in
  it. It is C: in the machine, with an overlay, so a run changes
  nothing in it.

`files.json` checks `SHADOW.EXE`. The scene uses `win16.conf`: the
built-in Windows 98 SE on a 640x480 desktop, the default machine and
CPU (a 486). 20000 cycles, from 1995-04-11 12:34:56, as `fixtures/kye`
runs.

## Scene: start

    python fixtures/run.py fixtures/shadowgate/start.plan.json \
        --setup win16 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `SHADOW.EXE`, from `[autoexec]`, with no input.
- **What it shows:** the game's windows at the entrance, with "Click to
  continue" and the opening text, at 10 and 20 s.
- **What it reaches:** KERNEL's `FindResource`, `LoadResource` and
  `LockResource` for its resources of types 2 and 10 (16 `[W16]` lines
  by 20 s, #4369).

## Results

On Windows with `e967859061399c0d523b627eea2b73b85e5a06d5`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 10000 | 10000000050 | 49815122 | `348e2224b1f1c3c41bef43933fe68720` | `97e81c130ae1a5c9ab04fac1577def93` |
| 20000 | 20000000050 | 49838216 | `348e2224b1f1c3c41bef43933fe68720` | `97e81c130ae1a5c9ab04fac1577def93` |

With #4710 (e9e8b307e), whose resource calls take time, the pictures
are the same and the instructions 49809398 and 49832492.
