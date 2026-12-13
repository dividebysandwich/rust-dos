# Final Fantasy VIII (PC, US)

## Release and setup

The 1999 US PC release by Square and Eidos, on five discs: an install
disc and four play discs. The game's own version is unknown, and no
patch is applied. The install disc's setup installed it on the
emulator's built-in Windows 98 SE, into
`C:\Program Files\Square Soft, Inc\FINAL FANTASY VIII`. The game was
then started once from that folder, which left `ff8input.cfg` beside
it, and the files the game writes as it runs (`app.log`, `temp.fi`,
`temp.fl`, `temp.fs`) were deleted from the copy. `files.json` has the
XXH3-128 of `FF8.exe`, of `binkw32.dll`, which plays the films, of
`ff8input.cfg`, of the `REGISTRY.REG` at the root of C:, and of disc 1's
CUE sheet and its one track.

- `--arg game=DIR` is that C: drive. The run puts an overlay on it.
- `--arg disc=FILE` is disc 1's CUE sheet, which is D:. The game reads
  its films and fields from it.

## Scene: infirmary

    python fixtures/run.py fixtures/final-fantasy-8/infirmary.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `FF8` from `[autoexec]`. The plan waits for the
  game's 640 by 480 mode (`game`), which it sets before the Square
  logos. The opening credits and title film play to about `game`+190 s,
  where x skips the rest of the film to the title menu. At `game`+200 s
  Up moves the hand from Continue to New Game, and at `game`+201 s x
  starts a new game. The opening film plays, and the first field, the
  infirmary, is up at `game`+405 s. Dr. Kadowaki's question, with the
  hand at its first answer, is on the screen from `game`+420 s to the
  last stop at `game`+480 s.
- **Setup:** `voodoo3.conf`: the built-in Windows 98 SE, a Voodoo3
  drawn in software (checked at every stop), `pentium_ii`, 128 MB, the
  installed drive as C: with an overlay, and disc 1 as D:. 150000
  cycles, from 1999-09-09 12:00:00.
- **What it reaches:** Direct3D's `DrawIndexedPrimitive` on the
  Voodoo3's Direct3D HAL, with 8-bit textures in video memory whose
  palettes have DDPCAPS_ALPHA and entries of alpha 0x7F, keyed with
  COLORKEYENABLE, and palettes that the game changes each frame
  (#4080, #4138). The title menu's and the dialog's hand cursor is
  such a keyed texture. The films play through Bink.
- **Limits:** no answer is chosen, and nothing is saved or loaded. The
  keys at the title come at fixed times after `game`; a build that
  reaches the title film's end more than 10 s later than these would
  press x on the menu, and Up and x then start Continue's screen
  instead. The shot at `game`+200 s shows whether the menu was up.

### Results

Builds: main at fb87b4594 and the branch of #4141 at 7aded3139, release
builds. Their instruction counts and named answers are the same at
every stop, and so are their pictures at 2 s, `game`+190 s and
`game`+300 s (the opening film). The other pictures differ in the
textured parts, as #4141 says. The branch's:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 2000 | 2000000003 | 280501743 | none | `db1ddbd0a23a45c19c47ac66899f753a` |
| game+190000 | 192010000010 | 2280198857 | none | `f9c0130fee8c7172f3ddf0bae372d19e` |
| game+200000 | 202010000003 | 3165450632 | `0eda944e9a6ab55edcea7e2cab8fe8fb` | `361270ec5e9b503ee0a43033f52e4c1b` |
| game+201000 | 203010000003 | 3315445876 | `8874043cb02d3824ac2c3a923f0831d9` | `0fe340f0b939e97e4812a56e80411cd1` |
| game+300000 | 302010000003 | 17600911517 | `432ac5e5427f2bd228c8b56c6d57e5c3` | `aedc7164ae91456f461d31b6a2b10dd6` |
| game+405000 | 407010000010 | 32243196213 | `4eaee4c6b2ba72e189e0a0c7e0d41fa7` | `ac1571c18de948f46b8115f674cba034` |
| game+420000 | 422010000003 | 33455405743 | `e6b83ad824003ffe03b8811c2cbca00a` | `22c4900f1bd548521ba970582fc52197` |
| game+450000 | 452010000003 | 35886833748 | `59b97f54a2e7050a91b5fee67a9cbb56` | `c49ea205dfbdb20f774ac1d87cc7a32b` |
| game+480000 | 482010000003 | 38318016860 | `b94230ce4150eb841a8f1872781fae76` | `aa3f706564768e85a3e9ff6ec0c3cd25` |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| game | wait_mode | 2010000003 | 281836237 | 0 |
