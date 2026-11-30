# Biosys

## Release and setup

The version of `BIOSYS.EXE` is unknown: it wasn't confirmed. Its
XXH3-128, and those of the second disc's sheet and track, are in
`files.json`.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `PROGRAM FILES\JUMPSTART SOLUTIONS\BIOSYS` in it.
- `--arg disc=FILE` is the game's second disc, a CUE sheet with its
  track beside it, which is D:.


## Scene: game

    python fixtures/run.py fixtures/biosys/game.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `BIOSYS.EXE` from power-on. Escape at 12 s skips the
  opening, and a click at 20 s picks "new game" in the menu. The stops
  with pictures are from 16 to 90 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, `svga_voodoo3`
  drawn in software (`video.voodoo.opengl` is false at every stop),
  `pentium_ii`, 64 MB, and the install as C: with an overlay. 200000
  cycles, from 1999-06-01 12:00:00.
- **What it reaches:** the game in play from 24 to 90 s. It draws with
  DirectDraw alone and flips about 60 times a second. From 24 s on it
  has 25 plain system-memory surfaces (`DDSCAPS_OFFSCREENPLAIN |
  DDSCAPS_SYSTEMMEMORY`, in `/api/win32/ddraw`).
- **Limits:** nothing is pressed after the click, so nobody moves. The
  emulator keeps up with the game at these settings, so the scene's
  frame rate is the game's own.

### Results

Build: main at 31a96938 (XXH3-128 of the program
`b28b0d9dc4ac051cb8e0f812f40471c5`), with the runner at 05056ef5. The
log saved with the build shows rust-dos compiled from one checkout.
One run from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 12000 | 12000000000 | 2364655735 | none | `727638895569c47b8ddd97916e301042` |
| 16000 | 16000000000 | 3162607490 | `d801a307012825a1ea27a36f167e4824` | `cfe3fccd7ec884b17599e762f43ee3b0` |
| 20000 | 20000000000 | 3962596540 | `d801a307012825a1ea27a36f167e4824` | `cfe3fccd7ec884b17599e762f43ee3b0` |
| 24000 | 24000000005 | 4633099200 | `22f5c7e301c5df8f982998fb350b36b7` | `7e1f1901cb079a7f08f9a42f7dc40292` |
| 26000 | 26000000000 | 4885422235 | `a4a4bbc4cf80b45169d173b53d87d549` | `64a9b58602be54e54a8a60c18cde7df9` |
| 30000 | 30000000000 | 5391923307 | `f6fcba5264d701936f74d1fc90f5490f` | `b7b3d33f2bb749a560b1d885e81235f8` |
| 40000 | 40000000005 | 6654003645 | `916f4e5bdbe60692a8299b4289388a76` | `8e7f5bd78707cf1157a8e752738ae07d` |
| 50000 | 50000000000 | 7913424102 | `b9ced1e6401ee77fab5846e3852f83e3` | `5f9104aaac10a81166381a87940c4825` |
| 60000 | 60000000000 | 9171615013 | `b45c4b94a6bb3534c75485667713388c` | `a404fc1cd48860d9eecf674e00968319` |
| 70000 | 70000000000 | 10432817287 | `ac4ccb5619f2d9086157718d3e0f45a7` | `cb79c529be1c30e684cfd316bd136be6` |
| 80000 | 80000000000 | 11693128980 | `f97ac5b3f07af7ec5ac5962b0ec14d6a` | `fe0aebf6a1e300eee947f6b63a76dcfb` |
| 90000 | 90000000005 | 12954645029 | `6159fa5478f177a82787e9a7ebe981e7` | `49d114dcf9dce38725e36b49c2a9780c` |
