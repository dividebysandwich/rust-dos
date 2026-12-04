# Hardcore 4x4 (1997)

## Release and setup

TNN Motor Sports Hardcore 4x4 (Gremlin Interactive), the European CD.
The game's exact version is unknown. The XXH3-128 of the program, of
its settings file and of the disc image are in `files.json`. Nothing
else in the install is, so another install can give other results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Program Files\Gremlin Interactive\Hardcore 4x4` in
  it.
- `--arg disc=FILE` is the game's CUE sheet, with its eight tracks
  beside it, which is D:.

## Scene: bgm-volume

    python fixtures/run.py \
        fixtures/hardcore-4x4/bgm-volume.plan.json \
        --setup game --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `4X4.EXE`. From the title menu it opens Options and
  Game Setup, and sets MUSIC from OFF to CD AUDIO (Enter, Right,
  Enter), which starts the CD's music. Back in Options, from 52 s, it
  takes SFX VOLUME and then BGM VOLUME to their lowest (Enter, Left 30
  times 300 ms apart, Enter, for each). At 90 s it takes BGM VOLUME to
  its highest the same way, with Right. Its input ends there.
- **Setup:** `game.conf`, the built-in Windows 98 SE, a Voodoo3 drawn in
  software (the menus don't use it), `pentium_ii`, 64 MB, the install
  as C: with an overlay, and the disc as D:. 150000 cycles, from
  1998-06-01 12:00:00. The audio peak is saved at every stop.
- **What it reaches:** the game's mixer (#2808). It opens it with
  `mixerOpen` and `MIXER_OBJECTF_HMIXER`, and BGM VOLUME sets the CD
  audio line's volume with `mixerSetControlDetails`. The peaks of the
  stops at 90 s (from 82 s) and 112 s (from 104 s), which have no
  input, are the CD music at BGM VOLUME's lowest and highest, with the
  sound effects at their lowest. Where the game
  has no mixer, BGM VOLUME says N/A and the keys don't change it.
- **Limits:** the peaks show whether the slider changes how loud the
  music is, and no more. The stops whose time had key presses hold the
  menu's own sounds too. The game's menus run in a window on the
  desktop in this setup.

### Results

Two runs, one of each build. Main: 49a44836 (XXH3-128 of the program
`fef6c40762f8569795a9acf71da909f4`), where BGM VOLUME says N/A. The
branch of #2808 at 1c15c589 (`7b1b2159ca5efc335f41ba4cce50cf09`),
where it is a slider. The CD plays track 8 at every stop from 46 s
(`audio.cd`), in both.

| Stop (ms) | Main: peak | Main: picture | Branch: peak | Branch: picture |
|---|---|---|---|---|
| 20000 | 32768 | `2bd696908426f6147484b60dbf699efd` | 32768 | `2bd696908426f6147484b60dbf699efd` |
| 30000 | 12800 | `3ea12a08bde3dba78612a621f3188fe1` | 12800 | `17e1f23d4a99325abf0af4a0464a2122` |
| 38000 | 12800 | `bcb52fdd13177af08fee9a78cd51d441` | 12800 | `bcb52fdd13177af08fee9a78cd51d441` |
| 46000 | 12800 | `6550cc784fac84030753f7d0698b793a` | 12800 | `6550cc784fac84030753f7d0698b793a` |
| 52000 | 19082 | `c4bd15cd15f79294fa4ff35a850cc934` | 15157 | `bd4c936a4e2259ecc969b8e44196d007` |
| 82000 | 16660 | `e21c2ca71f56869f408524da6b7ded27` | 15021 | `e6b12c6be4409f8d9788238930bcf52a` |
| 90000 | 12824 | `e21c2ca71f56869f408524da6b7ded27` | 0 | `7f8edf1b92850b33d30960857da67d2d` |
| 104000 | 12886 | `e21c2ca71f56869f408524da6b7ded27` | 11363 | `d0ff887cf1acdc88d0c36e398227e5f4` |
| 112000 | 12685 | `e21c2ca71f56869f408524da6b7ded27` | 12682 | `d0ff887cf1acdc88d0c36e398227e5f4` |

On the branch, the music is silent from 82 to 90 s, with BGM VOLUME
at its lowest, and as loud as on main from 104 to 112 s, at its
highest. On main the slider can't be moved, and the music plays at
the same level throughout.
