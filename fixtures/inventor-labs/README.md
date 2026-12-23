# Inventor Labs setup

English Windows CD, version unknown, no patches applied. Use an empty
folder as `empty` and the ISO image as `disc`. The C drive uses an
overlay. Use an existing work folder and a new run name for each build.

```sh
python fixtures/run.py fixtures/inventor-labs/setup.plan.json \
  --setup win98se --exe "$exe" --work "$work" --name "$name" \
  --arg "empty=$empty" --arg "disc=$disc"
```

The plan starts from power-on on built-in Windows 98 SE, Voodoo3,
Pentium II, 64 MB, 800x600 at 16 bits, 80000 cycles, with the clock
set to 1999-06-01 12:00:00.

This checks the Win16 installer SETUP.EXE in the CD directory
`INVENT\LEVEL1\LEVEL2\LEVEL3`. It is a separate program from the
root launcher in #4259. Check the release notes, destination and
first extraction dialog. On 69101cc2b the dialogs are wider and the
default font is bold. Both runs reach 9% at 11000 ms.

Picture hashes from `python fixtures/compare.py --table`:

| Time (ms) | Main 1ad5abebc | 69101cc2b |
|---|---|---|
| 7100 | `d8f1b23d5b0e236938c3cd5aff5063f2` | `8babcdfd94b2e2300966139de39c5cc7` |
| 9000 | `4c30292e008685ce1072c0662d7069f0` | `ee1fe140533b0176cbff1070437a0b27` |
| 11000 | `0068c71a862511879d7427008517dcbc` | `0099427e02e5e494aab527c85421279a` |

# InventorLabs: the buttons after the light bulb experiment

The scene of `bulb-buttons.plan.json`, for the game fix
`inventor-labs-bulb-buttons` (#4263). `game` is C: with the CD's version
of InventorLabs (1996, no patches) and its QuickTime 2.0.3 installed in
`C:\INVENTOR` and `C:\WINDOWS`, which the runner puts under an overlay, and
`disc` is the CD's ISO.

```sh
python fixtures/run.py fixtures/inventor-labs/bulb-buttons.plan.json \
  --setup voodoo3 --exe "$exe" --work "$work" --name "$name" \
  --arg "game=$installed" --arg "disc=$disc"
```

The plan starts the game on built-in Windows 98 SE (Voodoo3, Pentium II,
64 MB, 800x600 at 16 bits, 100000 cycles), clicks through its opening
and enters Edison's lab at 40 s. It opens the light bulb experiment, then
Investigations, Circuits, Investigations, Resistance, Investigations,
Edison's lab and the experiment again. From there it opens the diary, which
leaves the experiment open, then Investigations, Circuits and
Investigations, each with the buttons at the bottom.

With the fix each picture is the screen it is named for. Without it (a copy
of the setup with `game_fixes=none`), the picture at 83 s
(`investigations-2`) is Director's "Script error: Not a digital video
sprite", and the plan's next click ends the game. The last pictures are the
DOS prompt, though the run still reports `complete`. A build from before
the fix refuses the setup's `game_fixes` line, so run it from a copy
without that line.

## The same on Windows 98 SE

`win98se/invclk.c` starts the installed game and clicks through a route by
itself: the light bulb, the gears, Circuits and the gears (INVPLAIN.EXE), or
the light bulb, the diary and the gears (INVDIARY.EXE). It logs the windows
that are open after each click. In 86Box, Windows 98 SE has a window of the
class `ASISubWndClass` with the title "Director Player 4.0" after the last
click of both routes, which shows the script error:
`win98se/results-plain.txt` and `win98se/results-diary.txt`.
