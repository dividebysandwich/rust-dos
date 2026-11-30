# The Elder Scrolls Adventures: Redguard (1998)

## Release and setup

The USA discs, with the 3Dfx version of the game (`RGFX.EXE`). The
game's exact version is unknown. `files.json` has the XXH3-128 of its
two programs, of disc 2's CUE sheet and the seven files it names, and of
the Glide overlay, `GLIDE2X.OVL`, which is in the emulator's own folder.
Nothing else in the install is, and that includes the game's settings
and the registry, so another install can give other results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Program Files\Redguard` in it.
- `--arg disc=FILE` is the CUE sheet of disc 2, which is D:.

**This scene can't be played with the runner of #2491 alone.** The disc
is a CUE sheet, so the runner needs the change of #2479 too. That has
been reviewed, but isn't merged (2026-11-30).

## Scene: ship-fight

    python fixtures/run.py \
        fixtures/elder-scrolls-redguard/ship-fight.plan.json \
        --setup game --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `REDGUARD.EXE`, the launcher. The plan clicks Play
  at 15 s and holds Esc for 150 ms at 55, 60, 65 and 70 s. After that it
  sends no input. The stops go to 110 s.
- **Setup:** `game.conf`, the built-in Windows 98 SE, a Voodoo Graphics
  drawn in software (checked at every stop), `pentium`, 32 MB, the
  install as C: with an overlay, and disc 2 as D:. 300000 cycles, from
  1998-06-01 12:00:00.
- **What it reaches:** the launcher at 15 s, and a fight on a ship's
  deck from 75 s. The pictures from 75 to 110 s have Cyrus and at least
  one pirate. The card counts 807,350 triangles by 80 s and 2,946,909 by
  110 s (`video.voodoo.triangles`). With two or more workers, its
  triangles reach the workers' check for shared memory, but almost all
  take its shortcut, and none has texels to check
  (`fixtures/probe-voodoo-order/`).
- **Limits:** Cyrus gets no input in the fight. His health goes from 100
  at 75 s to 68 at 110 s.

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
| 15000 | 15000000003 | 260670 | `23c7bb62a6cbd0a13515aa4aa8cb7be7` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 55000 | 55000000266 | 7589372192 | none | `04685fd54b79b10307c183d780d76d95` |
| 60000 | 60000000000 | 8219297468 | none | `d5895a2eecd88178e63504516afacb91` |
| 65000 | 65000000000 | 8877788597 | none | `e2008537a6b860b08ce1137464228e0a` |
| 70000 | 70000000983 | 9506677054 | none | `d8a60259613cc106b8282f8180e934b4` |
| 75000 | 75000000000 | 10977357251 | `903a93d9b282aff919ea2bd5915922c8` | `807d2942b1008e55a25a3ee56af0c5fd` |
| 80000 | 80000000000 | 12475177947 | `7fc668ff31fecec198d0f5316eda6dc3` | `ff71cd8f96923447bca8c5f15c5b9633` |
| 90000 | 90000000000 | 15471320856 | `629839899f4b2e8f539b5b6cf29c64cc` | `694d329e35d80bc3751134fd793d54b8` |
| 100000 | 100000000000 | 18467479844 | `c75e437db79aa035521bed6a46e43e3b` | `82bc1bba03d764104ef3262b4900d9cf` |
| 110000 | 110000000000 | 21463576156 | `6e346a2727f409c10d76c48d4d704695` | `4ea87ce603bed36826e8c159fad1607c` |
