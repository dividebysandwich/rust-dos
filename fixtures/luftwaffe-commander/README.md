# Luftwaffe Commander (1998)

## Release and setup

The US CD, version 1.0 (its README is dated 12/05/98), installed with
the disc's `SETUP.EXE` in the built-in Windows 98 SE: Typical, the
default folder, and the DirectX and DirectX Media the setup offers. No
patch from the publisher was found. The XXH3-128 of the program, the
libraries it ships, the registry, the CUE sheet and the file it names
are in `files.json`. Nothing else in the install is, and that includes
the game's settings, so another install can give other results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Program Files\SSI\Luftwaffe Commander` in it.
- `--arg disc=FILE` is the CUE sheet of the CD, which is D:. The game
  reads its films and art from it.

## Scene: flynow

    python fixtures/run.py \
        fixtures/luftwaffe-commander/flynow.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `Luftwaffe.exe`, then Fly Now's dogfight. The plan
  clicks the opening film at 15 s and waits for the main menu's picture
  (`menu`), clicks Fly Now 500 ms after it, and waits for the loading
  screen with its gauge full (`loaded`). Its later stops count from
  that: F3 (the outside view) at 8 s, M (the map) at 18 s, M and F1
  (back to the cockpit) at 28 s, and the last stop at 43 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE with an 800x600
  desktop, a Voodoo3 drawn in software (checked at every stop),
  `pentium_ii`, 128 MB, the install as C: with an overlay, and the CD as
  D:. 50000 cycles, from 1998-12-05 12:00:00.
- **What it reaches:** the main menu at 15.18 s, the full gauge at
  19.9 s and the flight from 20 s. In flight the game calls MSVCRT's
  `malloc` and `free` tens of thousands of times a second each (#4496):
  the Win32 calls that `/api/stats` counts (`win32_calls.calls`) go
  from 1,840,451 at 27.9 s to 7,544,162 at 62.9 s. The card counts
  278,151 triangles by 27.9 s and 1,086,684 by 62.9 s
  (`video.voodoo.triangles`).
- **Limits:** the plane gets no input in flight but the view keys. The
  bands of different brightness in the map at 55 s are in the game's
  own map picture.

### Results

Build: main at 5a8e4794. Two runs of it gave the same results on one
PC, and met both waits at the same times. That doesn't show that they
always repeat. The hashes are XXH3-128 of the picture's dimensions and
decoded RGB pixels, as `compare.py` gives them.

| Stop (emulated ms) | Shot | Instructions | Picture | Triangles | Win32 calls |
|---|---|---:|---|---:|---:|
| 15000 | film | 704347 | `183f676141917835edaf7e4e6c0fbd04` | 0 | 18508 |
| 15680 | menu | 27133961 | `177b533007392b8868ba9933d0452405` | 0 | 87053 |
| 27900 | cockpit | 629370083 | `ae8512db48b24f907053acd60d91da97` | 278151 | 1840451 |
| 37900 | outside | 1078240791 | `0a6a3769b504c030a340d487233fe479` | 535418 | 3616821 |
| 47900 | map | 1491874300 | `c1bfba2c59b26976222a2b618507712b` | 545405 | 5299453 |
| 62900 | flight | 2206457637 | `ba49cd4e5ac706c8198926c69f1848ba` | 1086684 | 7544162 |

The waits: `menu` met at 15180 ms (2,528,242 instructions), `loaded`
at 19900 ms (230,795,833).
