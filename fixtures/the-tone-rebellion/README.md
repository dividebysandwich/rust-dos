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

Build: #2486 at 025b48ae (XXH3-128 of the program
`485bec3a86df7cc5db61286cc377d456`), with the runner at 96d2f7d3. The
log saved with the build shows rust-dos compiled from one checkout.
One run from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 5000 | 5000002730 | 134678095 | `4864b1713040273f7230bb8804eccb30` | `d21d752ec1268d5a9356264d99462bea` |
| 10000 | 10000000000 | 195756922 | `7b6d30c431e42e712b76b219b19d4c67` | `d21d752ec1268d5a9356264d99462bea` |
| 20000 | 20000002510 | 317914823 | `1441ec2f16697e3467439bf39592b3ce` | `d21d752ec1268d5a9356264d99462bea` |
| 30000 | 30000002150 | 440072712 | `69749e6e814741fe56917ce26060bcd2` | `d21d752ec1268d5a9356264d99462bea` |
| 40000 | 40000000190 | 562145195 | `458a06a9ebf7458fc686b364b0644ec1` | `d21d752ec1268d5a9356264d99462bea` |
| 50000 | 50000001710 | 685749393 | `b0e708ee97ded97604e2501fa96ddc6a` | `d21d752ec1268d5a9356264d99462bea` |
| 60000 | 60000000000 | 812679247 | `5e9afb28b4f6422add46d1e7c8e31e48` | `d21d752ec1268d5a9356264d99462bea` |

Main at 31a96938 (`b28b0d9dc4ac051cb8e0f812f40471c5`) gives the same
pictures. Its instruction counts are 3 to 28 lower and the stops'
emulated times differ by up to 2,730 ns at every stop, and its named
answers differ in the surface's address, which is 8 lower.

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

Build: #2486 at 025b48ae (XXH3-128 of the program
`485bec3a86df7cc5db61286cc377d456`), with the runner at 96d2f7d3. The
log saved with the build shows rust-dos compiled from one checkout.
One run from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 5000 | 5000002730 | 134678095 | `4864b1713040273f7230bb8804eccb30` | `d21d752ec1268d5a9356264d99462bea` |
| 8000 | 8000002510 | 171325523 | `cee01d460d64abd1b4b6153b095b1eef` | `d21d752ec1268d5a9356264d99462bea` |
| 12000 | 12000002500 | 327995119 | `9262fe3a77c086d3445d2707390ac058` | `d21d752ec1268d5a9356264d99462bea` |
| 13000 | 13000000140 | 367214888 | none | `d21d752ec1268d5a9356264d99462bea` |
| 16000 | 16000000520 | 492965008 | `28459d4517fcab645a7951c007cd90b3` | `d21d752ec1268d5a9356264d99462bea` |
| 17000 | 17000001370 | 532727763 | none | `d21d752ec1268d5a9356264d99462bea` |
| 20000 | 20000002110 | 585248633 | `a7033c3726c79927931778b46a3f4390` | `d21d752ec1268d5a9356264d99462bea` |
| 22000 | 22000000200 | 615136217 | none | `d21d752ec1268d5a9356264d99462bea` |
| 25000 | 25000000730 | 660371050 | `f03964904e05a65f36147d67e268fa9a` | `d21d752ec1268d5a9356264d99462bea` |
| 27000 | 27000000360 | 690489238 | none | `d21d752ec1268d5a9356264d99462bea` |
| 30000 | 30000002480 | 735705255 | `3c5bd45228f4b962c4cb6ee278da6ece` | `d21d752ec1268d5a9356264d99462bea` |
| 40000 | 40000000000 | 886641286 | `ad30e728ec48ec3c7bebdc3f06c29be8` | `d21d752ec1268d5a9356264d99462bea` |
| 50000 | 50000001130 | 1037917578 | `0da4565b8f893f234728326840ef8335` | `d21d752ec1268d5a9356264d99462bea` |
| 60000 | 60000001550 | 1189363020 | `2b8637e0d41ed457cd1510b757882e0e` | `d21d752ec1268d5a9356264d99462bea` |

Main at 31a96938 (`b28b0d9dc4ac051cb8e0f812f40471c5`) gives other
instruction counts at every stop (2,672 higher to 28,056 lower), other
input delivery times, and other pictures at 20, 25, 30, 40, 50 and 60 s.
Its named answers differ in the surface's address, which is 8 lower.
Where the counts part is in #2486's description.
