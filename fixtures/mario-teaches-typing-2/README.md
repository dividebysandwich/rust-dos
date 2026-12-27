# Mario Teaches Typing 2

The MARIO2 CD, version 2.0 according to the installed readme, without
patches. The game needs the Win16 codec registration added in #4267.
Before that fix it exited with FF at the missing `MSVIDEO.ICInstall`.
The plan uses the dialog pictures from main after the dialog changes
in #4270.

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
custom type. The plan waits for an opening picture of the student menu
before sending Escape, because the intro and the menu share a graphics
mode. That picture matched at the wait and again 500 ms later, before
the later samples showed the animation. After the quit dialog, the plan
waits for the DOS video mode and the `D:\MARIO>` prompt.

## Results

Windows release build c054321da7f1d85ddf40f819ab8c291cc77e9ef4 from
power-on through 25760 emulated ms. The named answers cover the video
width, height and mode. Picture and answer hashes are XXH3-128. Audio
peaks indicate mixer activity only. Two fresh replays matched at all
12 stops and all 12 waits.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 100 | 100000003 | 14581281 | none | `b776ab75cf554236a362bfac03bd9682` | 0 |
| welcome+500 | 2180000010 | 249855197 | `77f77b59a577cdc5a786c43832c452d0` | `b776ab75cf554236a362bfac03bd9682` | 0 |
| directory+500 | 2760000010 | 250214522 | `40466c99915c3ecd65464234a7f5e6d7` | `b776ab75cf554236a362bfac03bd9682` | 0 |
| group+500 | 3340000010 | 250399126 | `0e34021c142369c174b002a8e896ce55` | `b776ab75cf554236a362bfac03bd9682` | 0 |
| ready+500 | 3920000010 | 250572633 | `0f420120dd060de0e1712189e804f24a` | `b776ab75cf554236a362bfac03bd9682` | 0 |
| finish+500 | 5180000010 | 360375636 | `b4dfc9a4929db21c4e2c203eebd425fa` | `b776ab75cf554236a362bfac03bd9682` | 0 |
| shell+500 | 5760000010 | 397930109 | `8df1b425772520ade5d90ea02fb80935` | `ed4b2bc0b626f6ce4b835ea49be4ca24` | 0 |
| launcher+500 | 6450000010 | 397931308 | `98408c83f95ac7adc916ab63b6a10e14` | `ed4b2bc0b626f6ce4b835ea49be4ca24` | 0 |
| windows+11000 | 17640000010 | 420950923 | `d07bd138c32674b3bee52eecc84c89b2` | `b776ab75cf554236a362bfac03bd9682` | 32768 |
| students+500 | 24101455670 | 428850982 | `2b236ebffcf5995fa67c28919c303e25` | `b776ab75cf554236a362bfac03bd9682` | 31514 |
| confirm+500 | 24680000010 | 432871421 | `59fd7a1eaf64fba2f5f827eaa9e3068d` | `b776ab75cf554236a362bfac03bd9682` | 2864 |
| dos+1000 | 25760000010 | 432892678 | `66669f1dccf9b0fad6d44b6d9580b95c` | `ed4b2bc0b626f6ce4b835ea49be4ca24` | 49 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| welcome | wait_frame | 1680000010 | 249854044 | 1570 |
| directory | wait_frame | 2260000010 | 250213369 | 0 |
| group | wait_frame | 2840000010 | 250397973 | 0 |
| ready | wait_frame | 3420000010 | 250571480 | 0 |
| finish | wait_frame | 4680000010 | 360374483 | 680 |
| shell | wait_text | 5260000003 | 370606943 | 0 |
| launcher | wait_text | 5950000010 | 397930691 | 0 |
| windows | wait_mode | 6640000010 | 398254091 | 0 |
| students | wait_frame | 23600000010 | 428840801 | 5880 |
| confirm | wait_frame | 24180000010 | 432870218 | 0 |
| dos_mode | wait_mode | 24760000010 | 432891444 | 0 |
| dos | wait_text | 24760000010 | 432891444 | 0 |
