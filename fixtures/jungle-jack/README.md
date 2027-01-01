# Jungle Jack (1995)

The Danish release (Jungledyret) on CD, as eXoDOS sets it up: a
protected-mode game (DOS/4GW) that shows 320x240 in Mode X at 59.71 Hz
and sets the timer to 240 Hz. Version unknown. The game's files are given
in `files.json`, by their paths in the `installed` folder.

## Setup

`installed` is a folder with eXoDOS's layout: the game's archive from
eXoDOS unpacked into `eXo/eXoDOS/`, and its folder from eXoDOS's
metadata (`eXo/eXoDOS/!dos/JungleJa/`, with `dosbox.conf`) beside it.
The configuration sets `cycles=max` and mounts the game's folder as C:
and its CD image as D:.

## The scroll check

`scroll_check.py` checks the files in `installed` against `files.json`,
and stops if one differs. Then it imports `dosbox.conf` with the build
given, in a work folder of its own with `keyboard_layout=us`, so the
game runs with the profile the import made. It chooses the Sound
Blaster at eXoDOS's menu, goes past the intro to the main menu, starts
a one-player game and records a video of the player walking right,
until the first tree stump stops him. It prints the `cycles` line of
the imported profile, and the horizontal step between each pair of the
video's frames, in the game's pixels:

```
python fixtures/jungle-jack/scroll_check.py --exe BUILD --work DIR \
    --installed installed
```

The check can't be deterministic, as it compares `cycles=max` with
`auto`, and deterministic mode runs at a fixed speed. Its inputs follow
waits on the host's clock. The video is recorded at 60 frames a second
of the machine's time, so the machine isn't stopped for each frame, as
a breakpoint at the game's retrace wait would. Stopping at each frame
hides the uneven steps below. The video's 60 frames a second against
the game's 59.71 repeat about one frame in 200, which reads as a step of
0. It runs on Windows only, and needs ffmpeg, numpy, Pillow and
xxhash.

## Results

Steps of 3 pixels or more ("jumps") in three runs of each build, with
the frames of the walk the check counted:

| Build | Imported | Frames | Jumps | Mean step | Speed during the walk |
|---|---|---|---|---|---|
| main 67a9c8ffc | `cycles=max` | 257, 257, 269 | 23, 23, 25 | 0.82 | 175000 to 242000 |
| 8a5c88db9 | `cycles=auto` | 271, 267, 265 | 12, 8, 9 | 0.63 to 0.65 | 20000 to 26449 |
| main 31ee1115e | `cycles=auto` | 258, 264, 262 | 6, 7, 11 | 0.61 to 0.66 | 20000 to 30416 |
| c235da32c (#3132) | `cycles=auto` | 268, 254, 262 | 0, 1, 2 | 0.54 to 0.55 | 20000 to 30416 |

At `max` the jumps come every five to eight frames for as long as the
player walks, and the player sees a stutter. At `auto` they come in
the first second of the walk and in one stretch of some runs, and the
rest of the walk scrolls in steps of 0, 1 and 2 pixels. The speeds are
`/api/status`'s `cycles_per_ms`, read every quarter of a second (of the
third run, and of all runs from main 31ee1115e on).

Until #3132, most of the jumps came right after a step of 2 or 3 pixels
back: the game writes the next frame's pixel panning and Start Address
during the display, and rust-dos drew the new panning with the Start
Address the last retrace latched. With the panning latched at the end of
the retrace, as on the VGA, one run in three still had one such pair,
and another had two steps of 3, each after frames in which the game drew
nothing new. The mean step falls because the steps back no longer count
as 0.

## Scene: intro-escape

Escape during the intro, which ends it and opens the main menu, then a
one-player game:

```
python fixtures/run.py fixtures/jungle-jack/intro-escape.plan.json \
    --setup sb16 --exe BUILD --work DIR --name NAME \
    --arg game=GAME --arg disc=DISC
```

- `--arg game=GAME` is the folder with the game's `HUGO` folder
  (`eXo/eXoDOS/JungleJa` in `installed`), and `--arg disc=DISC` its CD
  image, `CD/Hugo_CD.iso` there. `intro-escape.files.json` has the files.
- `sb16.conf` copies the archive's Sound Blaster 16 settings in place, as
  eXoDOS's menu does, and starts HUGO.BAT, with a 486, 32 MB, 60000 cycles
  and no game fixes.
- Escape goes in 12 s after the intro's first 320x240 picture. The plan then
  waits for the main menu, whose picture stands still, and presses Enter.
  The stops are the intro right before Escape, the menu, and the level 8 s
  after Enter.

Before INT 00h moved to DOS's data segment (main 5422d0396), the game ends
at Escape with "Intern programfejl. Spillet er afbrudt." and the wait for
the menu times out. The game looks at the menu's animation before it has
loaded it. Through a null pointer it reads the dword at 0000:0000, INT
00h's vector, as how long the animation's picture stays up, as a signed
number, and while the time isn't up it does nothing. With F000h as the
vector's segment the number was negative, so it went on to the next
picture, and called a function through another null pointer. DOS has the
vector in low memory (`fixtures/probe-dos-int0-vector/`), so the number is
positive.

Results of 48dcd1c7f (the same in two runs) and 15a795e37:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000266 | 19382440 | `a1952ee1da4a6b48c3d5bcf353782b58` | `785f6cef82774fbdfa23ebdff77af5b8` | 0 |
| intro+11000 | 18570000016 | 272746268 | `ec5f524d35b4d8187573b995ee51b185` | `785f6cef82774fbdfa23ebdff77af5b8` | 951 |
| menu+1000 | 23780000950 | 335805725 | `f39b7e4102add07c7fff29f34098bd2c` | `785f6cef82774fbdfa23ebdff77af5b8` | 2684 |
| menu+9000 | 31780000316 | 419994846 | `4ca702ee2aac7e4a77769315ca059d57` | `785f6cef82774fbdfa23ebdff77af5b8` | 5339 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| intro | wait_mode | 7570012250 | 107492706 | 6560 |
| menu | wait_frame | 22780000416 | 332560413 | 3140 |

### In 86Box

On the `dos` preset of `docs/86box-games.md` (Pentium II 350, 64 MB, Sound
Blaster 16), with the DOS of Windows 98 SE, `rtcesc.asm` (RTCESC.COM N, our
own) pressed Escape N seconds after it was loaded, right before HUGO.BAT. N
was 10 and 40 with HIMEM.SYS and EMM386.EXE NOEMS, and 25 with HIMEM.SYS
alone. Each time the intro stopped there and the game's demo played after
it, with no crash. In a run with no key the intro played on to its end, more
than 60 s. Pictures taken every 5 s show the main menu before the demo for
25. A run with N at 62 didn't crash either, but the intro was about to end by
itself. The menu starts the demo by itself after a time that depends on the
CPU's speed: about 5 s or less there, about 4 s in rust-dos at 500000 cycles
and 28 s at 60000.
