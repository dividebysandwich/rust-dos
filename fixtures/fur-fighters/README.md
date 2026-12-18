# Fur Fighters (PC)

## Release and setup

The 2000 PC release by Bizarre Creations and Acclaim, from its CD,
which already holds Acclaim's last patch, 1.2 (`furfighters.exe` of
1,810,432 bytes). The CD's setup installed it on the emulator's
built-in Windows 98 SE, into
`C:\Program Files\Acclaim Entertainment\Fur Fighters`. `files.json`
has the XXH3-128 of `furfighters.exe`, of `Mss32.dll`, which plays its
sound, and of the CD image.

- `--arg game=DIR` is that C: drive. The run puts an overlay on it.
- `--arg disc=FILE` is the CD image, which is D:. The game needs it.

## Scene: level-start

    python fixtures/run.py fixtures/fur-fighters/level-start.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `FURFIGHTERS.EXE` from `[autoexec]`. At 10 s the
  game's "Change device" box is up (Direct3D HAL, 640x480x16), and
  Enter takes it; the plan then waits for the 640x480 mode (`game`).
  At `game`+30 s the title is up and Enter goes to the front end. Enter
  at +45 s, +49 s and +53 s picks Start New Game and the first empty
  slot, and t, e, s, t (one key at a time, from +57 s) name it. Enter at
  +61 s, and Enter at +69 s at Select Character starts the first level
  with Roofus. The level loads until about +85 s, its opening cutscene
  follows, and Esc at +125 s skips it. The game then loads again, and
  from about +160 s the level is up, with General Bristol's welcome on
  the screen at the last stop, `play`, at +200 s.
- **Setup:** `voodoo3.conf`: the built-in Windows 98 SE with an
  800x600 desktop, a Voodoo3 drawn in software, `pentium_ii`, 128 MB,
  the installed drive as C: with an overlay, and the CD as D:. 200000
  cycles, from 2000-11-01 12:00:00. The plan has no ToadForce setup: on
  the ToadForce drawn in software the game's logos and loads take
  longer in emulated time, so the input at these times lands on other
  screens.
- **What it reaches:** the game's front end and the change from it to a
  level, which runs the game fix `fur-fighters-level-effects` (#4540,
  for #4506): rust-dos's log says the game was patched, and the patched
  pool reset calls the game's own free-all of its effect list. In live
  runs a build without the fix quits to the desktop at the end of the
  level's load most times, as the game does on a real PC with a Sound
  Blaster. In this deterministic run main gets through, and the list is
  empty at every reset: the branch's extra instructions are 7 a reset,
  the call and the free-all's path for an empty list. So the scene shows
  that the patch is applied and changes nothing else, and it shows
  neither the quit nor the free-all removing a node. Direct3D on the
  card's HAL in the front end and the level, DirectInput keys, and Miles
  Sound System's DirectSound output.
- **Limits:** the level isn't played, and nothing is saved or loaded.
  The input after `game` is at fixed times, with no wait for each
  screen: a build that reaches a screen at another time sends the input
  to another one, and the shots show where it was. Waits for the front
  end's and the level's starts (at 00461BCB and 00477763) weren't met in
  this game's runs, so they aren't used.

### Results

Builds: main at ffd340017 and the branch of #4540 at 109b8ca05 (its fix,
as merged), release builds, setup `voodoo3`, each run from power-on in a
fresh checkout of this scene. Both reach the level. Their pictures and
audio peaks are the same at every stop. From `game`+30 s on, each stop
has 14, 21, 28 or 35 more instructions on the branch: 7 for each pool
reset by then, the call of the free-all that the fix adds, which finds
the list empty. The branch's run:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000005 | 103730 | `65f0c706801e3a3238fb998b74931242` | `06d25f6e35ee554dfcd4e746fa03f4dd` | 0 |
| game+30000 | 40180000000 | 4873542227 | `c3622c226a6e59a070cd4b7b22b10851` | `2e22619778679d3e61048e146a28bffa` | 0 |
| game+45000 | 55180000005 | 6950306017 | `95cae603ccecc860496692dc53c2766c` | `85a8e0619017c86c2f6bc217d9b65582` | 3992 |
| game+49000 | 59180000000 | 7248001390 | `3176778ad1ee9da7895b8c9bf345e31e` | `da2e46a4dcc779850e9b3038be082982` | 24386 |
| game+53000 | 63180000000 | 7550603344 | `137cc09da8cd614ef10f246e7614ca35` | `accdaf4d3640f9a9cf084a16ef8f9aa1` | 24076 |
| game+57000 | 67180000005 | 7838756111 | `b9e88c609798457a6c9be17034809620` | `bceb634d6e69943d271c966e6d6d99b6` | 29992 |
| game+58000 | 68180000005 | 7911316232 | none | `e15871c46d278fd58ac4ea796ad03e8d` | 24628 |
| game+59000 | 69180000005 | 7983836764 | none | `7c9efbf127cfd5634bcf57fbf1cb6b1c` | 25851 |
| game+60000 | 70180000005 | 8056392128 | none | `66e85402c47064cf388bd07fafeb7773` | 25829 |
| game+61000 | 71180000005 | 8128958976 | `aacd9876d8e2f78c1e0ccd3a766b94f8` | `e5007453d6ecb20ec32233b4678059f9` | 28531 |
| game+69000 | 79180000000 | 8828486674 | `4bd93e3670f3c0355f1c22bf925d8b81` | `c7ef41eb9ad88dff10b6c34baa0be7cc` | 25391 |
| game+80000 | 90180000000 | 10936127738 | `7c146d9cf29f6fdb643e3a87c8a31e34` | `64e2f43e23cce3adb5850f567322ac17` | 32768 |
| game+90000 | 100180000000 | 12927693901 | `91e40b74ee609c8b51fe3beb59da2f10` | `073d221bcbb96dfd29751ed62a7bcc27` | 3017 |
| game+100000 | 110180000000 | 14879636142 | `a1845c8dac175b5db297570d9f39e3f1` | `abc378e79e40b0a5e1d0a81a591e89e0` | 11125 |
| game+110000 | 120180000005 | 16512063212 | `916051bf8d7cd9207577aa4495080ece` | `9b7abe91344c0d399649761a61321d7c` | 17671 |
| game+120000 | 130180000000 | 18390522549 | `44accaecba1e155d46965031e9b66c8a` | `7328ee3e729d45e4604ce1ff2c7f7e0b` | 32768 |
| game+125000 | 135180000000 | 19287299808 | none | `a9d0c9c1da41bb42f2c92dcb8460f7f4` | 16987 |
| game+140000 | 150180000000 | 22272246425 | `7c146d9cf29f6fdb643e3a87c8a31e34` | `2de981ab67de162423a1987894d7caf4` | 10235 |
| game+160000 | 170180000000 | 25638965162 | `96113fc61a59a4f37a4698945ef90658` | `c5f6917e569218275dcb172e90678c6b` | 11848 |
| game+180000 | 190180000000 | 27963363415 | `b000a0628283bd8d3fbf01e77c7a5c31` | `9dfe68c5c4f6df67dfdeb55312da2a2a` | 26722 |
| game+200000 | 210180000000 | 30855661852 | `b4549aebc42668d15e3efa186632a380` | `8b99f5488dab7d98062887a7e8449d73` | 1161 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| game | wait_mode | 10180000000 | 29621838 | 0 |
