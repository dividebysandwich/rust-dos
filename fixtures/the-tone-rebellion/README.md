# The Tone Rebellion

## Release and setup

The scenes run the game patched to 1.31E: the disc's setup
(InstallShield, default folder `C:\Program Files\Tone`) run on
rust-dos's built-in Windows 98 SE, then `Float.exe` from the
publisher's 1.31 English patch copied over the installed `FLOAT.EXE`.
The disc's own game is 1.16E. The XXH3-128 of `FLOAT.EXE`, and of
the disc image's sheet and track, are in `files.json`.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `PROGRAM FILES\TONE` in it and the registry the setup
  wrote.
- `--arg disc=FILE` is the game's disc image, a CUE sheet with its
  track beside it, which is D:. The game reads its music and intro
  from the disc.


## Scene: menu

    python fixtures/run.py fixtures/the-tone-rebellion/menu.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `FLOAT.EXE` from power-on with no input. The
  stops with pictures are at 5, 10, 20, 30, 40, 50 and 60 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE,
  `svga_voodoo3` drawn in software (`video.voodoo.opengl` is false at
  every stop), `pentium_ii`, 64 MB, and the install as C: with an
  overlay. 100000 cycles, from 1999-06-01 12:00:00.
- **What it reaches:** the main menu from 5 s, in 640x480 with 8
  bits, with the title and then the credits moving over it. The game
  draws with DirectDraw alone into one plain system-memory surface
  (`DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY`, 640x480, 8 bits,
  in `/api/win32/ddraw`) and blits it to the primary: it doesn't
  flip (`activity.flips` is 0).
- **Limits:** one surface that stays for the whole scene, so the
  scene doesn't reach creating and releasing surfaces, many surfaces
  or large ones.

### Results

Build: main at 31a96938 (XXH3-128 of the program
`b28b0d9dc4ac051cb8e0f812f40471c5`), with the runner at 05056ef5. The
log saved with the build shows rust-dos compiled from one checkout.
One run from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 5000 | 5000000000 | 134678067 | `4864b1713040273f7230bb8804eccb30` | `37231cf7c4892a973d741365c84f474f` |
| 10000 | 10000000040 | 195756896 | `7b6d30c431e42e712b76b219b19d4c67` | `37231cf7c4892a973d741365c84f474f` |
| 20000 | 20000000000 | 317914817 | `1441ec2f16697e3467439bf39592b3ce` | `37231cf7c4892a973d741365c84f474f` |
| 30000 | 30000002420 | 440072709 | `69749e6e814741fe56917ce26060bcd2` | `37231cf7c4892a973d741365c84f474f` |
| 40000 | 40000000460 | 562145192 | `458a06a9ebf7458fc686b364b0644ec1` | `37231cf7c4892a973d741365c84f474f` |
| 50000 | 50000001980 | 685749390 | `b0e708ee97ded97604e2501fa96ddc6a` | `37231cf7c4892a973d741365c84f474f` |
| 60000 | 60000000090 | 812679226 | `5e9afb28b4f6422add46d1e7c8e31e48` | `37231cf7c4892a973d741365c84f474f` |

## Scene: islands

    python fixtures/run.py fixtures/the-tone-rebellion/islands.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `FLOAT.EXE` from power-on. A click at 8 s picks
  "New Game", one at 13 s picks a tribe (the sign on the right), one
  at 17 s the arrow at the bottom right. Two more clicks at the same
  place at 22 and 27 s were recorded with it. The stops with pictures
  are from 5 to 60 s.
- **Setup:** as `menu`.
- **What it reaches:** the menu at 5 and 8 s, the choice of a tribe at
  12 and 16 s, and from 20 s a view of islands that move from stop to
  stop. The same one plain system-memory surface at every stop.
- **Limits:** as `menu`. Whether the view from 20 s is the game in
  play or a screen that waits for a choice wasn't confirmed: nothing
  is picked there.

### Results

Build: main at 31a96938 (XXH3-128 of the program
`b28b0d9dc4ac051cb8e0f812f40471c5`), with the runner at 05056ef5. The
log saved with the build shows rust-dos compiled from one checkout.
One run from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 5000 | 5000000000 | 134678067 | `4864b1713040273f7230bb8804eccb30` | `37231cf7c4892a973d741365c84f474f` |
| 8000 | 8000000000 | 171325517 | `cee01d460d64abd1b4b6153b095b1eef` | `37231cf7c4892a973d741365c84f474f` |
| 12000 | 12000000000 | 327995114 | `9262fe3a77c086d3445d2707390ac058` | `37231cf7c4892a973d741365c84f474f` |
| 13000 | 13000000410 | 367214885 | none | `37231cf7c4892a973d741365c84f474f` |
| 16000 | 16000000790 | 492965005 | `28459d4517fcab645a7951c007cd90b3` | `37231cf7c4892a973d741365c84f474f` |
| 17000 | 17000001640 | 532727760 | none | `37231cf7c4892a973d741365c84f474f` |
| 20000 | 20000002050 | 585247222 | `e9777340b7e901d002af6a35b1c208ef` | `37231cf7c4892a973d741365c84f474f` |
| 22000 | 22000002470 | 615138889 | none | `37231cf7c4892a973d741365c84f474f` |
| 25000 | 25000001150 | 660366387 | `05e41ea623f80a61d4b57b9a7bf3a690` | `37231cf7c4892a973d741365c84f474f` |
| 27000 | 27000000300 | 690490852 | none | `37231cf7c4892a973d741365c84f474f` |
| 30000 | 30000002620 | 735687089 | `8335e23f99f42d43b34b1c0946d3a9af` | `37231cf7c4892a973d741365c84f474f` |
| 40000 | 40000001530 | 886643609 | `800aca60d5a34772edc69f8003a0eb65` | `37231cf7c4892a973d741365c84f474f` |
| 50000 | 50000000660 | 1037892476 | `a1db83652468d015a3d721578aac0147` | `37231cf7c4892a973d741365c84f474f` |
| 60000 | 60000001790 | 1189334964 | `3bf424282f2da01ac05642b717f6b048` | `37231cf7c4892a973d741365c84f474f` |
