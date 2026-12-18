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
  clicks the opening film at 15 s, Fly Now in the main menu at 20 s,
  presses F3 (the outside view) at 35 s, M (the map) at 45 s, and M and
  F1 (back to the cockpit) at 55 s. The stops go to 70 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3 drawn
  in software (checked at every stop), `pentium_ii`, 128 MB, the install
  as C: with an overlay, and the CD as D:. 50000 cycles, from
  1998-12-05 12:00:00.
- **What it reaches:** the main menu at 20 s and the flight from 35 s.
  In flight the game calls MSVCRT's `malloc` and `free` tens of
  thousands of times a second each (#4496): the Win32 calls that
  `/api/stats` counts (`win32_calls.calls`) go from 2,860,449 at 35 s to
  8,463,662 at 70 s. The card counts 411,155 triangles by 35 s and
  1,336,039 by 70 s (`video.voodoo.triangles`).
- **Limits:** the plane gets no input in flight but the view keys. The
  bands of different brightness in the map at 55 s are in the game's
  own map picture.

### Results

Build: main at 5a8e4794. Two runs of it gave the same results on one
PC. That doesn't show that they always repeat. The hashes are XXH3-128
of the picture's dimensions and decoded RGB pixels, as `compare.py`
gives them.

| Stop (emulated ms) | Shot | Instructions | Picture | Triangles | Win32 calls |
|---|---|---:|---|---:|---:|
| 15000 | film | 704347 | `183f676141917835edaf7e4e6c0fbd04` | 0 | 18508 |
| 20000 | menu | 239727083 | `177b533007392b8868ba9933d0452405` | 0 | 636286 |
| 35000 | cockpit | 980642333 | `7c24020eee3a94bda83bc27c1620d7bb` | 411155 | 2860449 |
| 45000 | outside | 1422935271 | `36c0d67df6858c87ba3d7fed0ab6c2b1` | 636939 | 4615851 |
| 55000 | map | 1832644903 | `c1bfba2c59b26976222a2b618507712b` | 645245 | 6255468 |
| 70000 | flight | 2570171990 | `22d94fb09d6ad0a1c6f4112df4d0b282` | 1336039 | 8463662 |
