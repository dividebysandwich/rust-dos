# Amok (CD)

## Release and setup

The disc is a hybrid: `AMOK.BAT` in its root starts the DOS version
(DOS/4GW), and `AMOKFILS\FILES95\MENU.EXE` is the Windows 95 launcher.
The disc's release is unknown. Its CUE sheet's and tracks' XXH3-128 are
in `files.json`. Both versions play the music from the disc's audio
tracks.

- `--arg installed=DIR` is C:, under an overlay. It holds only
  `DIG.INI`, which the disc's DOS sound setup (`SETUP.BAT`, Miles Sound
  System 3.50C) writes when the Sound Blaster 16 is chosen with its
  default settings. `files.json` checks it, and that the folder has no
  `AMOKTEMP.EXE` (the copy of the game that `AMOK.BAT` makes) and no
  `WINDOWS`.
- `--arg disc=FILE` is the disc's CUE sheet, which is D:.

Both scenes need both arguments.

## Scene: level1-dos

    python fixtures/run.py fixtures/amok/level1-dos.plan.json \
        --setup dos --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `AMOK.BAT`, the intro, and the attract demo, which
  Escape at 30 s ends. Enter at 34 s starts a new game, and its
  briefing runs into level 1 by 62 s. Up is held for 3 s from 62 s,
  Left for 0.6 s from 66 s, F9 turns the music off at 70 s and on at
  74 s, and Up is held for 2 s from 78 s. The last stop is at 82 s.
- **Setup:** `dos.conf`, the `svga` adapter (checked at every stop),
  `cpu=pentium`, 16 MB, a Sound Blaster 16 at 220h with IRQ 7, 8-bit
  DMA 1 and 16-bit DMA 5, the emulator's defaults. The configuration
  names them so that a change to the defaults doesn't move the card
  away from the one `DIG.INI` names. 150000 cycles, from 1996-12-01
  12:00:00.
- **What it reaches:** VESA mode 110h (640x480, 15 bits) through the
  bank window, with no linear frame buffer, and page flips by the VBE
  display start: `video.vbe` and `activity.flips` at every stop, with
  2,882 flips at 82 s. The disc's audio tracks through MSCDEX: track 2
  in the intro, track 5 in the level, paused and played again by F9
  (`audio.cd`). The log has four `[MSCDEX] Play audio` lines, one of
  track 2 and three of track 5; the game plays the track from its start
  again after the pause.
- **Limits:** one stretch of level 1, with nothing fought. `audio.peak`
  mixes the effects with the CD audio, so it shows that there was
  sound and no more.
  `compare.py` doesn't compare logs, so count the `[MSCDEX] Play audio`
  lines in both runs.

## Scene: level1-win

    python fixtures/run.py fixtures/amok/level1-win.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** the disc's launcher, `MENU.EXE`. A click on "Amok
  Win95" at 8 s starts the Windows version: the intro, and the attract
  demo, which Escape at 38 s ends. Enter at 42 s starts a new game,
  Escape at 46 s ends its briefing, and level 1 has started by 54 s,
  after another Escape at 50 s. Up is held for 3 s from 58 s, Left for
  0.6 s from 62 s, and Up for 3 s from 66 s. The last stop is at 70 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3
  drawn in software (checked at every stop), `pentium_ii`, 64 MB. The
  configuration makes `C:\WINDOWS\TEMP`, where the game copies its
  program. 150000 cycles, from 1996-12-01 12:00:00.
- **What it reaches:** DirectDraw at 640x480, 16 bits, on the Banshee's
  desktop (`video.name`, `activity.flips`). The disc's audio tracks
  through MCI's CD audio device: 14 `WINMM.mciSendCommandA` calls in
  the log, track 2 in the intro and track 5 in the level (`audio.cd`).
  Translated code makes no writes to the Voodoo3's memory: the named
  answer `dynrec.calls.dev` (`/api/stats`) is 0 at every stop.
- **Limits:** one stretch of level 1, with nothing fought. At 38 s the
  picture is one frame of the demo's white flash between two shots,
  drawn on every other line. `audio.peak` mixes the effects with the CD
  audio, so it shows only that there was sound. `compare.py` doesn't
  compare logs, so count the `mciSendCommandA` calls in both runs.

### Results

Build: main at f4c8e5f1. The log saved with the build shows all 22 of
the workspace's packages compiled from that commit's checkout, and none
reused, and has the `Running` lines of `src/lib.rs` and `src/main.rs`.
Each scene was run twice with the runner at f4c8e5f1, with the same
results.

level1-dos:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000003 | 990925102 | `43ae0cb371781fca1d53e8a572aeda01` | `bbf799312ec25d6b2426093751391712` | 0 |
| 20000 | 20000000036 | 2080930483 | `92db43e708ba2f2f50cfb872b3da49ec` | `d5b34e8df0111a4cfd0b8d6a11ee05b3` | 0 |
| 30000 | 30000000003 | 3193648625 | `c0db979de4393bd7ed3194a6b287db4c` | `978191af177828d6d228ca78f07ca87a` | 1963 |
| 34000 | 34000000003 | 3422406416 | `2db2f70e693bd2f4ff30d09f443e7d31` | `5a274948a7593f2fa6ced16833cfbbff` | 3048 |
| 46000 | 46000000003 | 4985256604 | `2c7618e4aab1b2a180cf5ee3d02c189b` | `c04833204ced9b2058602d798adfe988` | 3984 |
| 62000 | 62000000003 | 7037643547 | `5221507e16223e3b1b71fe859dacf40c` | `a5aff636b8cd24251cb96e104a858b09` | 2885 |
| 66000 | 66000000003 | 7460299961 | `1b1abcc0e18a9ed57a6f1bfe3a8188e3` | `8ec95546213a30cf86d6117ed0a4b324` | 682 |
| 70000 | 70000000523 | 7880831374 | `737fd785ca47883030d3d4e3f924f686` | `103743c7d5ca719862f17fcf25f8fd51` | 2451 |
| 74000 | 74000000003 | 8297934736 | `3b6f53224e4ce9d622c678a212b70abc` | `34a11dd4b84842ad101b95046b6a04ba` | 881 |
| 78000 | 78000000003 | 8715076500 | `730fdaf59cb759f6fc4dcb7572d844a3` | `ba0ad31b63eb0bd4c415c8fd6fb11473` | 682 |
| 82000 | 82000000003 | 9130541094 | `223a004dc771ee6aa820b8bae189f652` | `b14213ea65fcc019c707f7426046c6f5` | 929 |

level1-win:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 8000 | 8000000010 | 330112 | `5d822c32ba53a8e38d1618fc71dfca7d` | `cebf996ac393b5f4ea062e1aa1a63cb3` | 0 |
| 20000 | 20000000003 | 1743935867 | `183bf5baec180cb31ec7a7fc7ffd5cef` | `59ecec00fac1615cfca19fab30dc9c96` | 0 |
| 38000 | 38000000003 | 4440069162 | `6a2027920b78e5062708f5997dfa275d` | `1ded30243cc7155a804dafde1a6db00e` | 1971 |
| 42000 | 42000000010 | 4779472494 | `27a4760eb1b037884cd49c676bd38f0a` | `6d5612fed2560d532db94fa5e900dec4` | 3426 |
| 46000 | 46000000003 | 5375275065 | `d824acb3236af9863d46e967a522c849` | `1bb71f0537e1d7f02aa66dfb8dc2826d` | 5943 |
| 50000 | 50000000003 | 5972106008 | `9d9ef7b8b15ada994e0d1cadb1d97016` | `98ec29b1b8ee686cdc81ead59ca33d37` | 6042 |
| 54000 | 54000000003 | 6572097308 | `7817767f87cf0652461e5d371a08ed1b` | `fef6cb2b8b7bc4e1709463f0bec0a289` | 933 |
| 58000 | 58000000003 | 7172089244 | `3fff0810550c40d87120e7c9591ee45a` | `93532c74185a3737690a9c5c5ece5cd9` | 1097 |
| 62000 | 62000000003 | 7772040196 | `22272a3004f736d534e42c020f39d575` | `28f1b76d5b3fcac4008f860989eb4f26` | 988 |
| 66000 | 66000000003 | 8372028876 | `e36acf7639aa2d64bcab0422d0bb6aad` | `a5ee01063a89f32784ab90460d48f92e` | 2427 |
| 70000 | 70000000003 | 8971979828 | `65b45246e93a1c42b5f86b4d6da4456e` | `d27035b7b9cf7a38d1aba4ce4a8b01aa` | 1076 |

## Scene: dxsetup

    python fixtures/run.py fixtures/amok/dxsetup.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** the disc's launcher, `MENU.EXE`. A click on
  "Install Direct X" at 5 s starts the disc's DirectX 3 setup, which
  lists the installed components' versions by 14 s. A click on
  "ReInstall DirectX" at 14 s has it compare the system directory's
  files with its own, and by 40 s it asks to restart the machine.
- **Setup:** as level1-win: `voodoo3.conf`, the built-in Windows 98 SE,
  a Voodoo3 drawn in software (checked at every stop), `pentium_ii`,
  64 MB. 150000 cycles, from 1996-12-01 12:00:00.
- **What it reaches:** `GetFileVersionInfoSizeA` and
  `GetFileVersionInfoA` on the system directory's files, called from
  DSETUP.DLL at 01732A82 and 01732AA4 (the log's `[W32]` lines).
  At 14.110 emulated seconds, the return breakpoint at `lin:01732A82`
  has `EAX=00000148` and the string at `lin:0051C868` is
  `C:\WINDOWS\SYSTEM\DSOUND.VXD`. The trace's matching
  `GetFileVersionInfoA` call succeeds with this path and size. Setup
  queues the files it would replace in `C:\WINDOWS\WININIT.INI`.
- **Limits:** the scene stops at the restart prompt, so nothing in
  `WININIT.INI` is carried out. `compare.py` doesn't compare the
  overlay, so hash `WININIT.INI` in both runs.

### Results

Builds: main at `00cebe3105511fbcb7792756a5cf697e7a5b1c82`, and
`0ef4a0c30bdddd52a451b471dc9b137493ddc4ab`, which reports the installed
DirectX version from `DSOUND.VXD`. Each build gave these results twice,
and `WININIT.INI`'s XXH3-128 was `3079809eab7fec96265ed00534f41aa4` on
both:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 5000 | 5000000010 | 323438 | `5d822c32ba53a8e38d1618fc71dfca7d` | `8b8d75e87ab0d66554054e2ea2be5153` |
| 14000 | 14000000010 | 413167 | `805fac64e6dafc51a2a877f8174b3817` | `8b8d75e87ab0d66554054e2ea2be5153` |
| 40000 | 40000000010 | 703355 | `4304e0ae2d61236581c7210de4262017` | `8b8d75e87ab0d66554054e2ea2be5153` |

## Scene: dxsetup-restart

    python fixtures/run.py fixtures/amok/dxsetup-restart.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** dxsetup's stops, then a click on OK at (320, 268) at
  40 s, the answer to the restart prompt, and a shot at 60 s.
- **Setup:** as dxsetup.
- **What it reaches:** DXSETUP.EXE calls
  `ExitWindowsEx(EWX_REBOOT)`, whose windows all accept. The built-in
  Windows restarts and carries out `WININIT.INI`: the log has
  `USER32.ExitWindowsEx(00000002, 00000000)`, then "Boot: Windows
  restarts" and WININIT.INI's lines. Made for #3873's regression check,
  where main 37bfdc9ec and 94ca0ad15 gave four identical shots and the
  same 16 boot lines.
- **Limits:** the input is at fixed times, with no waits.
