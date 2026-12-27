# Beetle Crazy Cup (2000)

## Release and setup

The CD, installed with its `SETUP.EXE`, and set to 640x480x16 in its
VideoSetup. The game's exact version is unknown. The XXH3-128 of its
program, the CUE sheet and the file it names are in `files.json`.
Nothing else in the install is, and that includes the game's settings
and the registry, so another install can give other results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Beetle Crazy Cup` in it.
- `--arg disc=FILE` is the CUE sheet of the CD, which is D:.

## Scene: urock-race

    python fixtures/run.py \
        fixtures/beetle-crazy-cup/urock-race.plan.json \
        --setup game --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `beetle.exe`, then a Quick Race on the U-Rock track.
  The plan presses Esc at 30 s, G at 36 s, Q at 39 s, O at 43 s, Enter
  at 47 s, S at 50 s, P at 62 s and Space at 76 s. After that it sends
  no input. The stops go to 150 s.
- **Setup:** `game.conf`, the built-in Windows 98 SE, a Voodoo3 drawn in
  software (checked at every stop), `pentium_ii`, 128 MB, the install as
  C: with an overlay, and the CD as D:. 150000 cycles, from 2000-06-01
  12:00:00.
- **What it reaches:** the Quick Race menu at 48 s, the car selection at
  60 s, the track's introduction at 74 s, and the race from 84 to 150 s.
  The card counts 4,775,305 triangles by 84 s, 6,226,418 by 90 s and
  15,564,203 by 150 s (`video.voodoo.triangles`). With two or more
  workers, its triangles reach the workers' check for shared memory,
  texels included (`fixtures/probe-voodoo-order/`).
- **Limits:** the picture at 34 s is black, and why isn't known. The car
  gets no input in the race. It's in the same place from 84 to 120 s,
  and is turned towards the barrier from 130 s. Why isn't known. The
  race's clock gains about 10.4 s in 10 emulated seconds. Whether the
  game or the emulator causes that isn't known.

### Results

Build: d84600f3 (#2491). Two runs of it gave the same results, one with
`RUST_DOS_VOODOO_THREADS=0` (the runner's normal setting) and one with
`--voodoo-workers default`. One run of main at 0a645d16 with
`--voodoo-workers default` gave them too. All three were on one PC. That
doesn't show that they always repeat. The emulator doesn't report its
number of workers, so the records show only what was set.

The runner was a private copy, made from 0a645d16's tools, the change of
#2479 at d4d5357a (CUE sheets) and #2491's `--voodoo-workers`. No commit
has that runner. The XXH3-128 of its `run.py` is
`14fb035c195ef862266cb64bf5a8de00`.

A second private copy has #2479 at 40d80eb5 instead. One run with it,
of main at 0a645d16 with `RUST_DOS_VOODOO_THREADS=0`, gave the same
results. The SHA-256 of its `run.py` is
`4ed07540071e39f1bb4eefca779c2ee354572788f30a44bcb38573f163063816`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 30000 | 30000000010 | 412055 | none | `debd78bbed72460c63e28b4003f08fbf` |
| 34000 | 34000000003 | 587114256 | `b51a10493295171c22c46cedc2200d9a` | `470995783c36fa652542fd184874dada` |
| 36000 | 36000000003 | 886842203 | none | `9c05305c7e10c43153cedad85b59e689` |
| 39000 | 39000000003 | 1336634547 | none | `02e79c6a870cab72b6ae854abec06cdb` |
| 43000 | 43000000003 | 1936211675 | none | `00e901f19777f33a6f9e558515fc7ed7` |
| 47000 | 47000000003 | 2535814521 | none | `5b2993d1402805d6d29d7fe7a62ab52a` |
| 48000 | 48000000003 | 2677907850 | `0fd68b566b7dee854dd7eba87b2d2ead` | `3caab93641adb74766a4dcb8107c0439` |
| 50000 | 50000000003 | 2957116898 | none | `195fb1daacd6f9d56597d276f6eebbd6` |
| 60000 | 60000000003 | 4455755664 | `94a8712963733a6ea20a17623497f8d9` | `5166682cba4ddf0995226890c7a8a416` |
| 62000 | 62000000003 | 4755603126 | none | `a7bf2c02725e6bad425257eae4b9aea7` |
| 74000 | 74000000003 | 6527317364 | `cc5745b67d19a8fa0c977beeafa5b726` | `8abf2ea80577485034939fde09308104` |
| 76000 | 76000000003 | 6819981471 | none | `4960bd7b584f660f79ae1997c63ad746` |
| 84000 | 84000000003 | 8019263359 | `ef35d94bba88dd1324d8b81899bd0f20` | `6268990163060cf339f2da9288350fdd` |
| 86000 | 86000000003 | 8319215348 | `a60d7bb194ffa54dbfbd10277056516b` | `d8bf31937a308779af0a08e68c4e6f87` |
| 90000 | 90000000003 | 8919119128 | `22338324b407de4c7cfa0731ca945205` | `c6d1ae8e2d9d9e9ea4cd2731913fac82` |
| 100000 | 100000000003 | 10249687991 | `d9186fcd15e6472f4eacd49db923c96a` | `c60e1a6497a0e247320064abf678e49a` |
| 110000 | 110000000003 | 11313849287 | `671233a96a017124aee003f1b4d0eabc` | `8c69971895b69f1406cb82652bed2e69` |
| 120000 | 120000000003 | 12646990194 | `ab59427874f29c77ff54b6b5dc699c65` | `b97b1a3e5cac4bd7dac834b60110e76c` |
| 130000 | 130000000003 | 14100386370 | `8c388fb7faef5befc8ad702e54c38f19` | `36538e165fc0e1ea89fd2f4db4fb9e7d` |
| 140000 | 140000000003 | 15292537550 | `6760ce25fd60ffb229a433055dd348db` | `48596aad299c96c12c8b88f468e808ea` |
| 150000 | 150000000003 | 16417518823 | `7cd526a69fd088c279970b80abaf5251` | `90dbd14fb95db15cf757bdaac6b4eb59` |

### On the ToadForce

The `toadforce` setup of `urock-race.plan.json` runs the scene on the
ToadForce, drawn in software: `toadforce.conf` is `game.conf` with the
ToadForce for the Voodoo3 and a 16-bit desktop (`windows_color_depth=16`),
the Voodoo3's. Its named answers add `/api/win32/ddraw`'s `copies`. It
doesn't reach #940's change: its 8-bit textures are copied on the branch of
#940 as on its first commit (198 copies of 8,443,904 bytes), and the two
runs give the same results.
