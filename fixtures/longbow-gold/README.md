# Jane's AH-64D Longbow Gold

## Release and setup

Origin's three-CD release, English, version 1.03F on the discs, updated
to 1.04F with Origin's official patch `LBG104E.EXE` (1,050,971 bytes,
SHA-256 `31fe847f98876071c77aa75e95a5a3f6e7179a7a10207fab182e489a646e02be`).
Both scenes run 1.04F. The patch changes `WRAPDLL.DLE`, `FLIGHT.DLE`,
`TUTOR.DLE` and `OBJVIEW.DLE`, deletes `WAIL32.DLL` and adds
`MSS32.DLL`, `MSS16.DLL` and `MSSB16.TSK`; `LBWIN.EXE` stays the same.

The scenes take two arguments:

- `--arg installed=DIR` is a folder installed and patched as
  docs/compatibility.md's entry for the game says: disc 1's `SETUP.EXE`
  run with the built-in Windows into an empty folder, with High Detail
  Terrain and the folder it offers, `C:\JANES\LBGOLD`, then `LBG104E`
  and `PATCH` run in that folder. It holds `JANES`, and the `WINDOWS`
  folder and `REGISTRY.REG` that the setup left. It is C: in the
  machine, with an overlay, so a run changes nothing in it.
- `--arg disc2=FILE` is the image of disc 2, from which the game plays
  its films.

`files.json` has the XXH3-128 of `LBWIN.EXE`, `WRAPDLL.DLE`,
`MSS32.DLL` and `CDRVDL32.DLL`, which tell 1.04F from 1.03F, and of the
disc 2 image.

## Scene: exit-base

    python fixtures/run.py fixtures/longbow-gold/exit-base.plan.json \
        --setup windows --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc2=FILE

- **What it runs:** `C:\JANES\LBGOLD\LBWIN.EXE` from power-on. It
  reaches the airbase by 10 s, where the plan clicks the guard house,
  Exit to Operating System. At 12 s it clicks Yes in the confirmation.
  At 18 s the game's exit film plays, with sound.
- **Setup:** `windows.conf`, the built-in Windows 98 SE on `svga_s3`
  (checked at every stop), a Pentium and 32 MB. 100000 cycles, from
  1997-08-03 12:00:00.
- **What it reaches:** the start of the exit film, where 1.03F could
  stop with a page fault in `WRAPDLL.DLE` and a black screen (#3619).
  The fault depends on timing: on 1.03F this plan reached the same film
  without it at the build below, so the scene shows that 1.04F plays
  the film, and doesn't show the fault.
- **Limits:** the plan stops while the film plays, before the credits
  and the game's end.

## Scene: vcr-film

    python fixtures/run.py fixtures/longbow-gold/vcr-film.plan.json \
        --setup windows --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc2=FILE

- **What it runs:** `LBWIN.EXE` from power-on, as above. At 10 s the
  plan clicks the training building, at 12 s View Films on the
  clipboard, at 15 s the tape "Warrior on the Move", and at 17 s Play.
  At 20 and 26 s the film plays on the television, with sound.
- **Setup:** as exit-base.
- **What it reaches:** a training film read from disc 2, which on
  1.03F could stay black and silent (#3620).
- **Limits:** one tape. The other tapes and the films of missions
  aren't played.

## Results

Build: main at 09381f1a7, with the runner at 7bb9a7202. `cargo -v`'s
output for the build shows that cargo compiled rust-dos from a checkout
of that commit, with no `Fresh` line, and that it compiled `src/lib.rs`
and `src/main.rs`.

exit-base:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000000 | 279548475 | `d97b6c21c2fb30ca9a029e226722e733` | `7354949e68dee54f84eb6e42e3b05190` | 17664 |
| 12000 | 12000000210 | 288630583 | `fcb78c1b84e05e68027964eab8de49ec` | `9715ab0eecd0cf8cf98127cb0cb09f5a` | 17920 |
| 18000 | 18000000000 | 706896368 | `619a568f1e8f7c70fe9ed648cb0fc43f` | `344b68017035ca9ebbcaa24e7fcbd117` | 23040 |

vcr-film:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000000 | 279548475 | `d97b6c21c2fb30ca9a029e226722e733` | `7354949e68dee54f84eb6e42e3b05190` | 17664 |
| 12000 | 12000001140 | 293525589 | `4313d8f215e02d743083b9906ff080f4` | `9cc69826e814dd7b57e224dea8f335ae` | 17920 |
| 15000 | 15000000350 | 308608148 | `6e6e47bf062ab0bedbb7a0d746cc4d20` | `a6ce6556e7b1237fad22349c1d2b22b2` | 18688 |
| 17000 | 17000000010 | 314141613 | `3a87b8f379843d0927245207acdb392f` | `76100308632db01857995f2562e38789` | 18944 |
| 20000 | 20000000000 | 462097339 | `d18742120171f9ce9bccc20d578759df` | `78593f7fdfefcd93387770d6f29bc5ac` | 18688 |
| 26000 | 26000000780 | 995110883 | `e05d0eaed00c55b627cb599034945efb` | `68d4feafb3513645bc1cc38a007b1af2` | 16896 |
