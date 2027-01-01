# Need for Speed Underground 2 (2004)

## Release and setup

The release is the one of 2004 on 2 CDs, installed with its own setup,
without a patch. `--arg game=` is the folder that is C: in the machine,
with the game in
`Program Files\EA GAMES\Need for Speed Underground 2`, used with an
overlay. `--arg disc=` is the cue sheet of disc 2, mounted as a read-only
CD-ROM on D:, which the game needs to start. `files.json` checks
`speed2.exe` and the disc's image. The game runs on the built-in Windows
98 SE, through its D3D9.DLL and DINPUT8.DLL.

The game reads the first track's pregap when it starts, which the image
doesn't keep. The plan sets nothing for it: the default `cd_pregap=auto`
gives the game what it needs.

## Scene: quick-race

    python fixtures/run.py \
        fixtures/need-for-speed-underground-2/quick-race.plan.json \
        --setup software --exe RUST-DOS --work WORK --name NAME \
        --arg game=INSTALLED --arg disc=CUE

- **What it runs:** `SPEED2.EXE` from power-on, past its films to the
  title at 150 s. Enter goes on from there every 6 to 15 s: No to a new
  profile, the main menu, Quick Race, Circuit, its first track, the race
  options and the first car. At 215 s Enter takes the automatic
  transmission. The plan then waits for the game to set its keyboard's
  action map for the race (`race-keys`), and 4 s later holds the Up
  arrow to the end. Stops at 60, 150, 156, 166, 172, 180, 186, 192, 200
  and 215 s, and 5, 12 and 16 s after the wait. At the stop of 12 s it
  presses the left arrow for 0.4 s.
- **Setup:** `software.conf`: a ToadForce that draws in software,
  `pentium_iii`, 256 MB. 300000 cycles, from 2004-11-15 12:00:00.
- **What it reaches:** `WSAIoctl`, `WaitCommEvent`, `GetCommConfig` and
  `SetCommConfig`, which the game's loader looks up, and DirectInput 8's
  `EnumDevicesBySemantics`, `BuildActionMap` and `SetActionMap`, through
  which the game gets every key. The speedometer shows that the Up arrow
  arrives, and the last picture that the left one does.
- **Limits:** the menus have moving pictures, so each Enter comes at a
  fixed time, after the menu before it has long been up, and not after a
  `wait_frame`. The plan doesn't finish the race.

### Results

Build: d8d197480, a quick build. An earlier build of the same branch gave
the same instruction counts and pictures. On main (a8c6a428e) the game
ends with exit code 1 before its first window: its loader doesn't find
`WSAIoctl` (#3399). The plan's Enters then reach the desktop, and it
stops at 215 s with a timeout of `race-keys`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 60000 | 60000000000 | 13268351423 | `36e4217b6d007302a67d17eba38ff116` | `0790ffbbaf8724c41e765b99fa16cfec` |
| 150000 | 150000000000 | 29259734411 | `58e59d14df2a1bf5198f7b49363fb2db` | `46c4e3b84e72c8dfaa5e96211b2db048` |
| 156000 | 156000000003 | 29718427278 | `13a16a8698cb0af6f059becf93188c0e` | `fd0fda81d30e2ec1e72b097097e0b5a4` |
| 166000 | 166000000003 | 30814225077 | `ecca7a72e16ecb260d4ae5f9351dcb51` | `11b3615194f04c25aa8e2c3534505208` |
| 172000 | 172000000003 | 31895871709 | `cb73943206aad6849bf59f9b4c89f5ca` | `a356a2f5236df0058eda9d772cc5d13d` |
| 180000 | 180000000003 | 33413937816 | `25645ed37297ba8b26f05bb4ece65016` | `e781a511e49e4c340089f517c3175958` |
| 186000 | 186000000003 | 34864970300 | `b1179ac9ddaa9bc905a443a7215f229e` | `b25f5c38589da499173b1a829bffc83b` |
| 192000 | 192000000000 | 36651433521 | `cf1e92a6af0a8a744eb98eeab2529044` | `f374dff238afb044b69c6a853c20afa6` |
| 200000 | 200000000000 | 38296883757 | `f578f448b79859805493babdb45bf485` | `c948954c11e33a1064346cbcb4b5f300` |
| 215000 | 215000000000 | 41532496482 | `ecb1b7b574f6d00546455cdb0710ace4` | `86143d6f3b6e61b3e6b285ff3c01a6b1` |
| race-keys+5000 | 225130000000 | 44131224615 | `0b9388d570dccac7c61e4f624ef4b736` | `7bdb74260494f36ec1510d0f00dcbdd2` |
| race-keys+12000 | 232130000000 | 46208436825 | `e3950e472eaec42359ac3b9fa51b11d8` | `0fb73a3361da07d60a1db551ea1e3dfa` |
| race-keys+16000 | 236130000000 | 47388481376 | `7cad0dc762b4073684a384eea3138987` | `2833a6af267d6580b1c9bccc763355f5` |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| race-keys | wait_address | 220130000000 | 42643578110 | 4980 |
