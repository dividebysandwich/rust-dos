# Delta Force (1998)

## Release and setup

The US CD release, installed with its own setup on the built-in Windows
98 SE. `files.json` has the XXH3-128 of `DF.EXE`, of two of its data files
and of the disc. Nothing else in the install is checked, so another
install can give other results. The install has no saved soldiers: the
game makes the first one itself.

- `--arg installed=DIR` is the installed C: drive's folder, with
  `Program Files\NovaLogic\Delta Force`. It is C: in the machine, with an
  overlay.
- `--arg disc=FILE` is the CUE sheet of the CD, which is D:.

## Scene: mission1-walk

    python fixtures/run.py fixtures/delta-force/mission1-walk.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `DF.EXE` from power-on. Escape at 45 and 48 s skips
  the opening film and the title, A at 54 s takes the first soldier, S at
  58 s opens the single-player game, Enter at 62 s takes the first
  mission (Insurrection), and S at 66 s starts it. The mission is on
  screen by 100 s. The Up key is down from 100 to 110 s, for a walk.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3 drawn
  in software, `pentium_ii`, 128 MB. 150000 cycles, from 1999-06-01
  12:00:00.
- **What it reaches:** the game draws its terrain in software, with MMX
  loops that shift by constants it changes as it goes (0x0045752D,
  0x0045753B and 0x00457A47 are among its hottest places in the walk),
  and has another hot MMX loop at 0x0048AE28.
- **Limits:** the input is at fixed times, with no waits, and nobody
  shoots.

### Results

Build: main at bdfeb0382. Two runs, from power-on, with equal results.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 30000 | 30000000003 | 4137073869 | `5b2730629cc477ea12139b7dc62d0db7` | `a0def6fc78f1a2cdc370e17ee751892b` | 28092 |
| 45000 | 45000000003 | 6197340628 | `b98604e94f241182caca13fafeffcfe8` | `a41a272ba98b9d0b24bffeb3e6a0a84f` | 27038 |
| 48000 | 48000000003 | 6582207686 | `adaf34b639c8d2e58b635444fbb6db46` | `9fba47c797bd62ea82552052ddf06eca` | 26514 |
| 54000 | 54000000003 | 7354984238 | `134497d8802016f6ae5822fc8c966823` | `0c9a14d0f64ecc8a97b32743f780292c` | 19598 |
| 58000 | 58000000003 | 7815115095 | `839ffc18f0c8d1baa70fe70ce16ac1c8` | `842d2daa13596922e8b9353449969fae` | 26564 |
| 62000 | 62000000003 | 8306260947 | `bbafe68e2a33d3353f215b6aaa6859e5` | `a38544d1f5a327078c1d15bc794b5efe` | 28818 |
| 66000 | 66000000003 | 8828620009 | `79e942dd5e9c33be930dfe069fd60099` | `58c11eaecf1951b93a56ee761a39acfc` | 32767 |
| 80000 | 80000000003 | 10912296512 | `1e28ebfa5bd6d3a60768ce5529d10765` | `4112f30fd94f424e952b5bce28c7c14a` | 26428 |
| 100000 | 100000000003 | 13865071278 | `c1443f16539175fcad252ca2151b31c9` | `8e6f917ec335bffd485c0a036f40fcfb` | 7876 |
| 102500 | 102500000003 | 14228040797 | `020c9220ff69eac31ba3ba44d04ae803` | `bb4f8fbaecdeff05e2454bf4d00b7fc8` | 7868 |
| 105000 | 105000000003 | 14590298990 | `30ac4703245155576e1b473f2504a792` | `51049cac9c1dbcb3bd82fbc03a1b4546` | 383 |
| 110000 | 110000000003 | 15314783558 | `5a94a39bfc1c040a08f317e5b28de4ea` | `70ed462580390096abbc6e3868cf85ee` | 457 |
| 115000 | 115000000030 | 16038959776 | `cbc9fd84e2a84cae702c5c7d91646e48` | `5292ad05caf6434b0cdf51fb1d2fd45e` | 146 |
