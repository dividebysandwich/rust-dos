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

Until #3132, nearly all of the jumps were a step of 3 pixels back
followed by one of 4 or 5 forward: the game writes the next frame's
pixel panning and Start Address during the display, and rust-dos drew
the new panning with the Start Address the last retrace latched. With
the panning latched at the end of the retrace, as on the VGA, one run
in three still had one such pair, and another had two steps of 3,
each after two frames in which the game drew nothing new. The mean
step falls because the steps back no longer count as 0.
