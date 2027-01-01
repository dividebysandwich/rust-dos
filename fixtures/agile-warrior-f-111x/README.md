# Agile Warrior F-111X (1997)

## Release and setup

The English CD, installed with its own setup into `GAMES\AGILEWARRIOR`. The
game is version 1.0.1. No patch was found on the disc. `mission.files.json`
has the XXH3-128 of the two programs, the first mission's data and the
disc's two files.

- `--arg installed=DIR` is the installed C: drive's folder, with an overlay.
- `--arg disc=FILE` is the disc's CUE sheet. It is D:, a read-only CD.

`software.conf`: the built-in Windows 95, a Voodoo3 drawn in software,
`pentium_ii`, 128 MB, 100000 cycles, from 1999-06-01 12:00:00.

## Scene: mission

    python fixtures/run.py fixtures/agile-warrior-f-111x/mission.plan.json \
        --setup software --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `AW.EXE` from power-on. OK in the screen setup as it
  opens (Software MONO, 320x240), OK in the message that there is no
  joystick, Game Start, the first conflict on the map, and Enter in the
  briefing's film. It ends at the first frame of the mission.
- **What it reaches:** Retained Mode as the game uses it: CreateFace,
  AddFaces with a normal's number past the end, SetName, GetFaces,
  CreateDeviceFromSurface, and a user visual that has Direct3D light the
  ground with the scene's lights.
- **Waits:** each input waits for the picture of the screen it is for, and
  the last stop for the mission's first frame. A change of what the game
  draws moves the hashes of the waits.
- **Limits:** the scene can't go on. The game's frame limiter divides by the
  milliseconds of the last frame, and drawing with Direct3D takes no
  emulated time, so version 1.0.1 ends with a divide error in the next
  frames (#5774).

### Results

Two runs of one build were identical.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 4000 | 4000000010 | 4944 | none | `750d5e26bb9741127c10e2b6f9af4680` | 0 |
| setup+1000 | 5870000010 | 212664 | `a23a1a1d82b762bff71e2325db2d73de` | `94c2342de41365a811b695d1dec2e8d6` | 0 |
| joystick+1000 | 6990000010 | 349626 | `fab1deea74f7b70f983ea855ed4799b1` | `94c2342de41365a811b695d1dec2e8d6` | 18205 |
| menu+1000 | 10060000010 | 175643488 | `593875f13857c9c44636e8917c01a0f9` | `515905eb175f1497ee4dcc956cd091bd` | 14717 |
| map+1000 | 11450000010 | 175703153 | `565cc66d86064b7b34de02424b39c49a` | `515905eb175f1497ee4dcc956cd091bd` | 26153 |
| mission+0 | 22830000000 | 992005825 | `b5e8cadf38929a4381e725f35be7e7d6` | `515905eb175f1497ee4dcc956cd091bd` | 19801 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| setup | wait_frame | 4870000010 | 210358 | 0 |
| joystick | wait_frame | 5990000010 | 347320 | 10 |
| menu | wait_frame | 9060000010 | 175626947 | 1960 |
| map | wait_frame | 10450000010 | 175686629 | 210 |
| mission | wait_frame | 22830000000 | 992005825 | 5030 |
