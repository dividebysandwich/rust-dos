# The Monuments of Mars

## Release and setup

The four volumes of Scenario Software's 1991 shareware game, published
by Apogee: `MARS1.EXE` (First Contact) to `MARS4.EXE` (The Face), each
with its `.CF1`, `.CF2`, `.IGS` and empty `.SPD` file. The release has
no version number. `files.json` has the XXH3-128 of all 20 files.

- `--arg game=DIR` is the folder with the release's files, unpacked as
  they come, which is C:. Nothing is installed.

## Scene: title-level

    python fixtures/run.py \
        fixtures/the-monuments-of-mars/title-level.plan.json \
        --setup mars1 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `MARSn.EXE` from `[autoexec]`, where the setup
  `marsn` picks the volume. The game sets the CGA's mode 4, points
  INT 1Fh at an 8x8 font of its own for characters 80h-FFh, and prints
  its small text with INT 10h AH=09h in those characters. The title,
  with the volume's name under the copyright line, shows at 4 s
  (`title`), and the plan presses Space. The menu shows at 6 s (`menu`),
  and the plan presses J (Journey Onward). The first level shows at 8 s
  (`level`) with the status bar along the top (LEVEL, SHOTS, SCORE),
  and again at 10 s (`level-2s`).
- **Setup:** `mars1.conf` to `mars4.conf`, one for each volume, which
  set the machine that `--no-config` gives (`svga`, a 486, 16 MB), so a
  change of the defaults doesn't change the scene. C: has an overlay.
  3000 cycles, from 1991-06-01 12:00:00. The answers have the program,
  and the video mode at every stop.
- **What it reaches:** the video BIOS's characters in the CGA's
  graphics modes (`video::pixels::draw_char`), with the glyphs of
  80h-FFh from the table INT 1Fh points to (#3025).
- **Limits:** the input goes at fixed times. The game takes it at any
  time on the title and the menu, and both are whole a second or more
  before it. No other part of the game is played.

## Results

The pictures' XXH3-128 at each stop, by build: main at 67a9c8ff, and the
branch of #3098 at 7d3eab03, going by the commit that is built into each
program. The branch is on main at ab120126, whose 8 commits after
67a9c8ff don't touch the video BIOS. The branch's `cargo -v` logs passed
`tools/build_origin.py`.
Both builds stop at the same emulated times with the same instruction
counts, and the named answers are the same. The `menu` pictures are the
same. The others differ only in the volume's name on the title (rows 320
to 335 of the 400-line picture) and in the status bar (rows 0 to 15):
main draws them in CP437's accented letters, the branch in the game's
own font, reading "VOL. 1 - FIRST CONTACT" and "LEVEL 1 SHOTS 5 SCORE
0".

### Setup `mars1`

| Stop | Emulated time (ns) | Instructions | main 67a9c8ff | branch 7d3eab03 |
|---|---|---|---|---|
| `title` | 4000000416 | 4114071 | `9098a5efa11d0eccd55d8271bf348f00` | `9e8bfaae007b714e0b08cee82c6e5175` |
| `menu` | 6000000416 | 4814652 | `ae052e344f239214c447df167f830511` | the same |
| `level` | 8000000083 | 9992402 | `16b61ee44fe1430b8c422b6f8a464e75` | `b2beca61f4ca700be9d7bca1766e8eac` |
| `level-2s` | 10000000083 | 15213688 | `16b61ee44fe1430b8c422b6f8a464e75` | `b2beca61f4ca700be9d7bca1766e8eac` |

### Setup `mars2`

| Stop | Emulated time (ns) | Instructions | main 67a9c8ff | branch 7d3eab03 |
|---|---|---|---|---|
| `title` | 4000000416 | 4113087 | `a7998238017d921a6913508f24dcf96d` | `62b08895ef29da1edfcffdeea94ead64` |
| `menu` | 6000000416 | 4811694 | `ae052e344f239214c447df167f830511` | the same |
| `level` | 8000000083 | 9989436 | `50b37c032349ba991127b8b8758b56ed` | `6a128ad3c8e96186c373798e5a1f397b` |
| `level-2s` | 10000000083 | 15210717 | `50b37c032349ba991127b8b8758b56ed` | `6a128ad3c8e96186c373798e5a1f397b` |

### Setup `mars3`

| Stop | Emulated time (ns) | Instructions | main 67a9c8ff | branch 7d3eab03 |
|---|---|---|---|---|
| `title` | 4000000416 | 4112156 | `8afdad7577e5113bf22f9926ea1701d5` | `779c001e83b2645c29627e4960307a69` |
| `menu` | 6000000416 | 4810553 | `ae052e344f239214c447df167f830511` | the same |
| `level` | 8000000083 | 9988299 | `49eae2e93d47bc657962f8915a9daade` | `cf9357ef54b83a105c8d2d4618e358f5` |
| `level-2s` | 10000000083 | 15209606 | `49eae2e93d47bc657962f8915a9daade` | `cf9357ef54b83a105c8d2d4618e358f5` |

### Setup `mars4`

| Stop | Emulated time (ns) | Instructions | main 67a9c8ff | branch 7d3eab03 |
|---|---|---|---|---|
| `title` | 4000000416 | 4111464 | `7586c1c3448936e6eedcfa5dfdf8155c` | `6112756570bcffb32434021f992724fd` |
| `menu` | 6000000416 | 4809524 | `ae052e344f239214c447df167f830511` | the same |
| `level` | 8000000083 | 9987278 | `2ecbb8bd258182492caadbf0a586e0e9` | `0592e71c09eac61972be70bfb9c62b9e` |
| `level-2s` | 10000000083 | 15208562 | `d79d790a12559f998e8581e5d3946b02` | `37078c2ef2724ffac7c4cedc004fe814` |

