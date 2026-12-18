# Stratosphere: Conquest of the Skies (CD)

## Release and setup

The English CD of 1998 by Kodiak Interactive, one data track. The main
menu says "v1.00". No patch is applied. The disc's own setup installed
it on the emulator's built-in Windows 98 SE (Maximum Install) into
`C:\Program Files\Stratosphere`. `files.json` has the XXH3-128 of
`STRAT.EXE`, `SMACKW32.DLL`, `DEFAULT.STR` and the `REGISTRY.REG` that
the setup left at the root of C:, and of the disc's CUE sheet and its
track.

- `--arg game=DIR` is that C: drive, as the setup left it. The run puts
  an overlay on it.
- `--arg disc=FILE` is the disc's CUE sheet, which is D:. The game reads
  its films from it.

## Scene: flying

    python fixtures/run.py fixtures/stratosphere/flying.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `STRAT.EXE` from `[autoexec]`. Esc at 15, 18 and
  21 s skips the films. The plan then waits for the picture of the
  first menu (`menu`). It clicks Skip Tutorial at `menu`+2 s, then Game
  Options, Performance Options and 3D Driver, where it picks Primary 3D
  in place of the game's default, Software, at +13 s, and Accept
  Settings at +15 s. It goes back to the main menu at +18 s, and clicks
  Play Game at +21 s, Single Mission at +24 s and the Play Game button
  of the setup screen at +27 s: the first mission of Greyvale, The Crow
  Flies. The mission is on the screen at +48 s. The plan holds B for
  300 ms at +62.6 s, and the fortress is in build mode, with its camera
  close over the fortress, at +66.6 s. From +70 s it holds Up (forward
  thrust), with Right from +80 to +82 s, and lets go at +90 s. The last
  stop is at +95 s.
- **Setup:** `voodoo3.conf`: the built-in Windows 98 SE, a Voodoo3
  drawn in software (checked at every stop), `pentium_ii`, 64 MB, the
  installed drive as C: with an overlay, and the disc as D:. 150000
  cycles, from 1998-06-01 12:00:00. `toadforce.conf` (`--setup
  toadforce`) is the same with a ToadForce in its place, drawn in
  software (checked at every stop). There the game sets world matrices
  through `IDirect3DDevice2` and no projection, and doesn't turn fog on.
- **What it reaches:**
  - Direct3D 2's `DrawIndexedPrimitive` and Direct3D 1's execute
    buffers on the Voodoo3's Direct3D HAL, each through
    `pipeline::draw`. The emulator's log adds up to 1,201,168
    `IDirect3DDevice2_DrawIndexedPrimitive` calls and 150,520
    `IDirect3DDevice_Execute` calls by `menu`+95 s, more than 20,000
    draws a second in the mission. A line such as `x57 more` stands for
    that many more calls. The indexed draws that the log gives in full
    have more indices than vertices (4 vertices and 6 indices).
    `video.voodoo.triangles` is 721,063 at `menu`+48 s and 4,178,603 at
    `menu`+95 s. These counts are the same on main at 3ce399dde and at
    f99aa39a6.
  - The game's own default 3D driver, Software, draws in the emulator's
    software rasterizer, with `video.voodoo.triangles` at 0. The game's
    list offers Primary 3D, the Voodoo3, and Secondary 3D greyed out.
    The overlay keeps the choice to the run.
- **Limits:**
  - The mission isn't played: the fortress flies over the valley and
    meets nobody by the last stop. Nothing is saved or loaded.
  - The input in the mission comes at fixed times after `menu`, since
    its start shows no change of mode and its picture animates.
  - Without the game fix `stratosphere-key-presses` the game takes only
    some presses of B in the mission (#3308): in a test run, of presses
    4 s apart from `menu`+58.6 s, the first and the fourth did nothing.
    The plan presses it once, at a time that the game takes with the
    fix and without.

### Results

Build: main at f99aa39a6, a release build, with the runner at
f99aa39a6, which sets `RUST_DOS_VOODOO_THREADS` to `0`. The pictures
show the first film at 15 s, the menu at `menu`+2 s, the game options at
+8 s, the performance options at +11, +13 and +15 s, the game modes at
+24 s, the mission setup at +27 s, the mission at +48, +58.6 and +62.6
s, build mode at +66.6 and +70 s, and the fortress flying in build mode
at +80, +90 and +95 s. The pictures are the same as those of the plan's
first version, which pressed B at +58.6 s too, with main at 3ce399dde
and the branch of #3226 at 174f85616: the game didn't take that press.

This build predates the game fix `stratosphere-key-presses` (#3315). A
build of #3315's branch, which patches `STRAT.EXE`, gave the same
results up to `menu`+27 s, other instruction counts from `menu`+48 s
on, other counts of triangles from +58.6 s on, and another picture at
+66.6 s (1,288 pixels), with the fortress in build mode there too. A
check of a build with the fix compares it with main, not with this
table.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 15000 | 15000000003 | 1818405271 | `64d6d5d488e6100f4a8a8de79e51bd41` | `3114a30e3f3643572da59abb6f97b4f4` | 23167 |
| 18000 | 18000000003 | 2264516372 | none | `2a60c328b26ec44eed83353e65df8870` | 28620 |
| 21000 | 21000539063 | 2377845890 | none | `35fe99c28230d4f416ba68d16fa3dfa7` | 10282 |
| menu+2000 | 23400000010 | 2383504393 | `7ff35596586b6899bb437be93a76582d` | `4809fd779c47684e5d021331c9eccbd0` | 4527 |
| menu+5000 | 26400643810 | 2385002129 | none | `8581c8dff8b241e1dcc9409032ee4d0d` | 4728 |
| menu+8000 | 29400000010 | 2386516377 | `1fcdc4b56cc489b75cf2a25b3340c5d0` | `3bc793ac2366c52871fa49a1b2b7dd02` | 10409 |
| menu+11000 | 32400000010 | 2386855448 | `91d1c57bd52b234af91e0dada34c1a40` | `787aeb83fa90aecda2749cdf3af41eac` | 10679 |
| menu+13000 | 34400000010 | 2388461441 | `0d326954a881e552799bd685097c61e4` | `dad487a11f35c399de8cfa887fc789e7` | 5052 |
| menu+15000 | 36400000010 | 2388844598 | `31842490ea99dd2e5c36e72c918e34fb` | `a93d4da5216429199dc9a3d195100d61` | 6171 |
| menu+18000 | 39400000010 | 2389602238 | none | `4bb208daeb1d6bd75c47d6d85af450c7` | 10426 |
| menu+21000 | 42400715110 | 2390995804 | none | `6f7ce7b551942f11d3137c724a331c1a` | 8987 |
| menu+24000 | 45400000010 | 2396373018 | `27adfaaa55ebcc25f2b8f6ec50107d24` | `f166f04ceb304c3b4fea7d3dc0ab2756` | 6911 |
| menu+27000 | 48400043610 | 2428860410 | `b50b837f6948064dac714f1c3b90fe7f` | `c56fb140f5ca066eef446ff47d19ce05` | 5541 |
| menu+48000 | 69400000003 | 4401034674 | `0e101e81c1569361d75c1d122b508a0e` | `4a86ade514d6f79b218316cc1c5d93ad` | 14546 |
| menu+58600 | 80000000010 | 4911373200 | `eccd6525ecb31f3943007ab192911d8c` | `f67285b190a13ca0012210c642f53674` | 14294 |
| menu+62600 | 84000000003 | 5103648787 | `6bc4b2ae822dada160796a7fc56e1bc5` | `74e5081e63259f5b485592ed89712e7b` | 6875 |
| menu+66600 | 88000000003 | 5262168902 | `133bb4e6723d5c172995394583c0df3e` | `837a279d7d1890171aeb0e20af03b5ee` | 11013 |
| menu+70000 | 91400000010 | 5391891540 | `a4829d452e2910ce832acec2423b2514` | `8dd8500f656fbb1c5fa2834c0e44bb9f` | 9036 |
| menu+80000 | 101400000010 | 5771300496 | `dbee935f1f204d0c9e54454e89505583` | `14b97d9334bd91db3adf5164aad4d7bd` | 16382 |
| menu+82000 | 103400000003 | 5849696298 | none | `8429d62f947f0b14ff637b9966533167` | 13620 |
| menu+90000 | 111400000010 | 6159381536 | `25a95124c2cb0b27d0782a6f6d6ce80e` | `081500abe83a9f83b277e2ce0508ebe0` | 16006 |
| menu+95000 | 116400000010 | 6348289690 | `750b7e28e1b5631132ada5736dadb693` | `f139093f26802dbe5e1c152fea13f694` | 14320 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| menu | wait_frame | 21400000010 | 2382862394 | 320 |

## Scene: setup

    python fixtures/run.py fixtures/stratosphere/setup.plan.json \
        --setup setup --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

`setup.files.json` lists this scene's files: `--arg empty=DIR` is an
empty folder, with no `WINDOWS` in it, which is C: with an overlay,
and `--arg disc=FILE` the disc's CUE sheet, as above.

- **What it runs:** the disc's `D:\SETUP\SETUP.EXE` (InstallShield 5)
  from `[autoexec]`. It clicks Next on the welcome page at 45 s and on
  Choose Destination Location at 52 s, Minimal Install at 59 s and Next
  at 61 s. The last stop, at 68 s, shows Select Program Folder.
- **Setup:** `setup.conf`: the built-in Windows 98 SE, a Voodoo3 drawn
  in software (checked at every stop), `pentium_ii`, 64 MB. 150000
  cycles, from 1998-06-01 12:00:00.
- **What it reaches:** SHELL32's special folders. The setup gets
  Programs (CSIDL 2), the desktop folder (10h) and Start Menu (0Bh)
  with `SHGetSpecialFolderLocation`, and its Select Program Folder page
  lists the folders in Programs.
- **Limits:** it doesn't install anything: the scene ends on Select
  Program Folder.

### Results

Builds: main at a99974230, and the branch of pull request #3341 at
c91e94c8f, release builds. The first four stops are the same, picture
and instructions. At the last, main lists StartUp alone in Existing
Folders, and the branch Accessories, Online Services and StartUp, as a
Windows 98 SE install has them; the branch runs 508 fewer instructions
by then.

| Stop (ms) | Main's instructions | #3341's instructions |
|---|---|---|
| 45000 | 6748341402 | 6748341402 |
| 52000 | 7797094998 | 7797094998 |
| 59000 | 8845841372 | 8845841372 |
| 61000 | 9145835781 | 9145835781 |
| 68000 | 10194584624 | 10194584116 |

## Check: presses of B (#3308)

`presses.py` presses B in a mission over and over and counts the
presses that toggle build mode. Its `--help` says how.

- **Built-in Windows:** the runner can't stop in a plan and leave the
  emulator running, so start it as the runner does, with
  `--deterministic`, the plan's `--cycles` and `--start-time` and
  `--debug-server 127.0.0.1:0`. Send each stop's input through the
  debug server at the stop's time (`/api/control/resume` with
  `until_ms`, then `/api/input/batch`), up to the Play Game click at
  `menu`+27 s. With `menu` met at 21.4 s, as in the results, that click
  is at 48.4 s, and the mission takes B from 62 s. Then run
  `presses.py HOST --start 62000 --count 16 --gap 2000`. `--start` is
  emulated time from power-on and has to be later than the last stop
  sent. The emulator runs the game fix `stratosphere-key-presses` unless
  `game_fixes_off` names it.
- **Windows 98 SE, booted:** a Windows 98 SE drive with DirectX 7 and
  the Voodoo3 driver 4.11.01.1151, with `STRAT.EXE`, `SMACKW32.DLL` and
  `DEFAULT.STR` copied to a folder, and the game's key in the registry
  pointing there; `machine=svga_voodoo3`, `cpu=pentium_ii`, 128 MB, and
  the disc as D:. Windows loads the game unpatched. The pointer is
  steered with relative moves (`dx`, `dy`) of at most 4, which Windows
  doesn't accelerate, after a push into the top left corner. The
  game's menus as in the plan: Skip Tutorial, Game Options, Performance
  Options, 3D Driver: Primary 3D, Accept Settings, Return to Main Menu,
  Play Game, Single Mission, Play Game. In the mission, `/api/speed`
  sets the emulated CPU's speed, the game's snapshot counter (dword at
  linear 5EE6D4h) over emulated time gives its frames a second, and
  `presses.py HOST --free --count 16 --gap 3000` counts. The run at
  70000 cycles/ms pressed B 12 times, with `--count 12`.

Results on Windows 98 SE, booted in a release build of 174f85616 (#3226,
merged):

| Emulated CPU (cycles/ms) | Frames a second | Presses taken |
|---|---|---|
| 200000 | 75 | 4 of 16 |
| 160000 | 82 to 84 | 7 of 16 |
| 70000 | 25 | 11 of 12 |
