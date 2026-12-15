# Mario Teaches Typing 2

The MARIO2 CD, version 2.0 according to the installed readme, without
patches. This scene needs #4267. On main
`1ad5abebced46015c9d3a348d9f15167fd4bdf69`, the game exits with FF
at the missing Win16 `MSVIDEO.ICInstall`. The wait for `students` times
out, so the runner has no complete result to compare on that build.

## Install, launch and quit

Give `game` an empty folder for C: and `disc` the original ISO for D:.
The runner checks for the absence of the registry and the game's readme
on C:, so check that the rest of the folder is empty too. Each replay
installs under a fresh overlay and reads the CD without writing it.
Create the work folder outside the checkout.

```sh
python fixtures/run.py fixtures/mario-teaches-typing-2/launcher.plan.json \
  --setup game --exe "$EXE" --work "$WORK" --name first \
  --arg "game=$EMPTY" --arg "disc=$ISO"
python fixtures/compare.py --table "$WORK/first"
```

Repeat with `--name second` in the same work folder, then run
`python fixtures/compare.py --repeat "$WORK/first" "$WORK/second"`.
For two different builds leave out `--repeat`.

The plan boots the built-in Windows 98 SE setup at 640x480 in 256
colours on a Pentium II with 64 MB and a Voodoo3. It uses 150000 cycles
and starts at 1996-06-01 12:00:00. It takes the installer defaults,
leaves Reader unchecked and runs `RUNMARIO` from the CD's MARIO folder.
Escape skips the opening film. A second Escape at the student menu
opens the quit dialog, where Enter confirms the return to DOS.

Check `emulator.log` for one Win16 `MSVIDEO.ICInstall` at startup and
one `MSVIDEO.ICRemove` on quit, each returning 1, and a final DOS exit
code of 00. This checks registration and removal of a function for a
custom type. It does not show the game opening that codec or running
a lesson. Changes to dialog rendering or the animated student menu
can change the pictures the plan waits for.

## Results

Windows release build `0c3831fc9b253f569ac847f0bedac7cdb8f985cf`
from #4267, from power-on through 25760 emulated ms. The named answers
cover the video width, height and mode. Picture and answer hashes are
XXH3-128. Audio peaks indicate mixer activity only.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 100 | 100000003 | 14581281 | none | `b776ab75cf554236a362bfac03bd9682` | 0 |
| welcome+500 | 2180000010 | 249855197 | `46401631b40ce2b29f2799212e42766d` | `b776ab75cf554236a362bfac03bd9682` | 0 |
| directory+500 | 2760000010 | 250214912 | `c5b466b8caba87650350cb1f1411a07f` | `b776ab75cf554236a362bfac03bd9682` | 0 |
| group+500 | 3340000010 | 250399516 | `e3dcfb3c8888c269607614d031dc20cd` | `b776ab75cf554236a362bfac03bd9682` | 0 |
| ready+500 | 3920000010 | 250573023 | `7dea910fe6b56e4a210e856df72b8d9b` | `b776ab75cf554236a362bfac03bd9682` | 0 |
| finish+500 | 5180000010 | 360389498 | `09c187b2294003361c1485cfa553707a` | `b776ab75cf554236a362bfac03bd9682` | 0 |
| shell+500 | 5760000010 | 397943971 | `8df1b425772520ade5d90ea02fb80935` | `ed4b2bc0b626f6ce4b835ea49be4ca24` | 0 |
| launcher+500 | 6450000010 | 397945170 | `98408c83f95ac7adc916ab63b6a10e14` | `ed4b2bc0b626f6ce4b835ea49be4ca24` | 0 |
| windows+11000 | 17640000010 | 420964785 | `d07bd138c32674b3bee52eecc84c89b2` | `b776ab75cf554236a362bfac03bd9682` | 32768 |
| students+500 | 24101455670 | 428864844 | `2b236ebffcf5995fa67c28919c303e25` | `b776ab75cf554236a362bfac03bd9682` | 31514 |
| confirm+500 | 24680000010 | 432885283 | `96c7fb8ea0888785db7ea99c0438aab7` | `b776ab75cf554236a362bfac03bd9682` | 2864 |
| dos+1000 | 25760000010 | 432906540 | `66669f1dccf9b0fad6d44b6d9580b95c` | `ed4b2bc0b626f6ce4b835ea49be4ca24` | 49 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| welcome | wait_frame | 1680000010 | 249854044 | 1570 |
| directory | wait_frame | 2260000010 | 250213759 | 0 |
| group | wait_frame | 2840000010 | 250398363 | 0 |
| ready | wait_frame | 3420000010 | 250571870 | 0 |
| finish | wait_frame | 4680000010 | 360388345 | 680 |
| shell | wait_text | 5260000003 | 370620805 | 0 |
| launcher | wait_text | 5950000010 | 397944553 | 0 |
| windows | wait_mode | 6640000010 | 398267953 | 0 |
| students | wait_frame | 23600000010 | 428854663 | 5880 |
| confirm | wait_frame | 24180000010 | 432884080 | 0 |
| dos | wait_mode | 24760000010 | 432905306 | 0 |
