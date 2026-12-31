# Sorry!

## Release and setup

Hasbro Interactive's Sorry! of 1998, installed from its CD. The version
of `Play.exe` wasn't confirmed. `files.json` gives the XXH3-128 of the
installed program and `REGISTRY.REG`, and of the disc image.

- `--arg game=DIR` is the folder that is C: in the machine, with the
  install in `Program Files\Hasbro Interactive\Sorry!` and the
  install's `REGISTRY.REG`.
- `--arg disc=FILE` is the disc image, an ISO, which is D:. The game
  plays its films and music from it.

## Scene: four-computers

    python fixtures/run.py \
        fixtures/sorry/four-computers.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `PLAY.EXE` from power-on, started from `D:\SORRY!`.
  At 70 s a click on PLAY, at 82 s on Sorry!, at 92 s on Classic, at
  102, 105, 108 and 111 s on Computer for each of the four players, at
  114 s on Done, at 134 s on No teams and at 159 s on Play. The game
  is on the board by 189 s, and the computer players play it by
  themselves from then on. The stops with pictures are from 50 to
  229 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE,
  `svga_voodoo3` (checked at every stop by `video.adapter`),
  `pentium_ii`, 64 MB, the folder as C: with an overlay. 200000
  cycles, from 1999-01-01 12:00:00, with `audio_peak`.
- **What it reaches:** the game's MIDI music, which the emulator plays
  with its General MIDI synthesizer on the Ultrasound patches
  (`GusSynth`), mixed with the game's wave sounds and the PC speaker
  silent. `/api/stats` counts the synthesizer's voice frames and
  channel gains in `audio.gus_synth`, and the speaker's eighths of a
  frame in `audio.speaker_parts` and `audio.speaker_parts_held`.
- **Its plan has no waits:** the built-in Windows sets 640x480 at once
  and the menus animate, so the stops come at fixed times, which suits
  builds that don't change the game's timing, such as changes to the
  mixer. A build that does change it can send a click before the game
  takes it: look at the pictures.
- **The sound:** `fixtures/sound_capture.py` plays the plan as run.py
  does and keeps every frame the mixer made, and its `--compare`
  compares two such runs.

### Results

Build: perf/audio-silent-speaker-gus at 188a4469 (XXH3-128 of the
program `bec757a24f867457ece5ddb580907f6f`), with the runner at
813677de. One run from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 50000 | 50000000000 | 9397501762 | `2c6d5a422528144489a9fc9b2caf58ff` | `ae50757c3686e8e6f0b58ad654d296b3` | 32256 |
| 70000 | 70000000000 | 13394912758 | none | `180a032b1a530d452770ae375f9f3259` | 26112 |
| 82000 | 82000000000 | 15706257568 | `e5073d0583dcc254969b16a400600187` | `70087ee030acb2c52ea5d32adb865aa3` | 25731 |
| 92000 | 92000000000 | 17613271371 | `6ec840570213af5b59b685c868066ddb` | `6ec1f2937b52a21b73a91082b6113c01` | 23168 |
| 102000 | 102000000000 | 19468293808 | `1ae9a141e79e0d48ab997c4101d936e0` | `efdabc8d5e2a2665c5e3b0917d481ea6` | 25760 |
| 105000 | 105000000000 | 20052967568 | `71c328cd49e7c924d3b5dba92904da86` | `784468a12ebe537cce5ca310ca72280d` | 22931 |
| 108000 | 108000000000 | 20638376751 | `d8ffb64a0e6f3ddc56857d02f0b3e337` | `f3c7df3160e098a6f963f0e4277f90c2` | 24518 |
| 111000 | 111000000000 | 21225076538 | `24deba79eb014ce710c9243ed152de4a` | `c61225d1428b85ab9c91c5e2fe45a831` | 21669 |
| 114000 | 114000000000 | 21807905928 | `f013882df8a8f0d12d69816bafd7cb7e` | `a16a67bec5557ecb52aca443b7c19250` | 23418 |
| 134000 | 134000000000 | 25708517760 | `4b28502a5fb89e70330a1af2fadc1a5f` | `27c6d9da07682dabc516cbd0117f2150` | 26213 |
| 159000 | 159000000000 | 30624721984 | `f08ee118c6762a947f4092d2547811e6` | `064f62cdb0935965b8708710338a27b3` | 26426 |
| 189000 | 189000000000 | 36605566009 | `9fa58aae7389c2ae9a24efcf589a92b2` | `3c3fb58e0c2030b5c39f624798f12334` | 32767 |
| 199000 | 199000000000 | 38604115220 | `f5ec74d4ad546c080d70d24b51754586` | `4d29efdb7993785a7b1fec8d28b45e15` | 28634 |
| 209000 | 209000000000 | 40602685796 | `a2fef14be382c903257f6f397a225fe9` | `c46f1ee1f19760062867b9502a07a1b6` | 29018 |
| 219000 | 219000000000 | 42601244388 | `1bb610dc7fc4f8dd14387291d2672c07` | `a767bab8bd5f91e226334f55e792d0e1` | 32768 |
| 229000 | 229000000000 | 44599549226 | `b9644d70d139ebbc59b74543ef3cfe6a` | `5b91cae768c7c3299a9069376b059c48` | 32767 |

The sound: 10,098,899 frames, all those mixed,
`d51e7553f905ccc678553edf80b68c25`, peak 32768. At 229 s,
`audio.gus_synth.voice_frames` is 173,296,834 and
`audio.gus_synth.gains` 82, `audio.speaker_parts` 327,075 and
`audio.speaker_parts_held` 80,325,845.

Main at 77c2c456 (`dab30d27f5372f14d078c795b1a19029`), which builds the
same program as main at b46a109d, gives the same results and the same
sound.

## Scene: intro

This scene uses the same English CD and installed game, with
`SORRY.EXE` marked Retail 1.3. No patch was applied. Use a private
copy of the installation without MFC42 in the application folder or
Windows search directories. The scene's own `intro.files.json` pins
the programs, data, fonts, registry and disc and checks the absent DLL.

```powershell
rust-dos-lock shared --name mfc42-intro -- python fixtures/run.py fixtures/sorry/intro.plan.json --setup portable --arg "installed=$drive" --arg "disc=$disc" --exe $exe --work $runs --name intro --no-state-cache
```

Set `$drive` to that private copy, `$disc` to the ISO, `$exe` to the
emulator and `$runs` to an existing work folder. Use a new name for
each run. The portable setup uses the built-in Windows 98 SE desktop
at 800x600 with a Voodoo3, 64 MB and 60000 cycles. It launches
PLAY.EXE and samples the opening film without input. The first MFC42
implementation at 98f47a5d6 ends SORRY.EXE at ordinal 501 and returns
to the DOS prompt. With the window implementation at dfbf09d4c,
the game stays active and displays the intro at 640x480. This check
ends before the menu.

| Stop (ms) | Picture |
|---|---|
| 1000 | `cce3dfc2cf6a50d79ddfe8facef8a30d` |
| 2500 | `c9869aaf8e68b2af6cfbb93919bb687b` |
| 5000 | `189d3d3d57f00741a234fd603fb76372` |
| 7500 | `88f2b4f8b3ef3c0f104f2d7b9c077563` |

## Scene: menu

Use the same installed copy and original CD as for the intro scene.
The `menu.files.json` list checks that MFC42.DLL is absent from the
game folder, Windows, its system directory and the root of C. Keep
the original installation intact and use a private copy for this test.

```powershell
rust-dos-lock shared --name mfc42-menu -- python fixtures/run.py fixtures/sorry/menu.plan.json --setup portable --arg "installed=$drive" --arg "disc=$disc" --exe $exe --work $runs --name menu --no-state-cache
```

The variables have the same meanings as for the intro scene. The
portable setup uses 60000 cycles. The plan waits for the 640x480 game
mode and presses Escape four seconds later during the opening film.
It checks the menu and the moving pawns without clicking Play.

On main at `1a2cb646e`, the intro frame matches, then the game exits
at MFC42 ordinal 348. With the changes in `e4d47fc1e`, the game keeps
drawing the Play and Network menu. The times below count from the
mode wait. A separate Play click still needs ordinal 5981.

| After mode (ms) | Picture |
|---|---|
| 4000 | `b459f7fd0fbaf952809fe5fa8d685268` |
| 11000 | `3a8582b078382d234187e4e4335e5480` |
| 15000 | `cc6a15fadcc345926a9f7de4dad5aae9` |

## Scene: board

Use the same private portable installation, original CD and variables as
for the menu. Start with an unmodified registry and no MFC42.DLL. This
scene needs the MFC42 board support. Before it, the first click exits
SORRY.EXE at ordinal 5981 and the wait for Play fails.

```powershell
rust-dos-lock shared --name mfc42-board -- python fixtures/run.py fixtures/sorry/board.plan.json --setup portable --arg "installed=$drive" --arg "disc=$disc" --exe $exe --work $runs --name board --no-state-cache
```

Press Escape during the film, click Play, Sorry! and Classic, choose
Computer four times and click Done. Decline teams and start the game.
The pawns move across the menu and the edit caret blinks, so a full
picture hash would depend on the animation. Wait for the game to
create the menu buttons, then for it to focus the new controls after
each page change or player choice. The stops show each page before
the next click. The board wait uses the first turn's memory archive
construction. Follow the computer players for the next 50 seconds of
emulated time. Check that the cards and pawn positions change.

The portable replay on `b2edc8d4e` met all 12 waits and completed all
16 stops. The four pictures below count from the board wait. On
`88d7b7d3d`, the game exits on Play at ordinal 5981.

| After board (ms) | Picture |
|---|---|
| 5000 | `43635a2ebd64745761818960cf01fbeb` |
| 15000 | `2a387fb4449bc87e5afa7e6c506cc467` |
| 30000 | `5cf204fc05ad59a960f7402331603ef2` |
| 50000 | `2049bd635ff3e6ad807aba3baef83107` |

## Scene: book

Use the portable setup and original CD from the board scene. Select
Human for Red and Computer for the other three players. Start Classic
without teams. Once the board has settled and Red is prompted to draw,
click Game Book at the lower left. Check the last picture and the log.
The last picture should show Options. On a build without MFC42
message signature 23, the game exits on WM_SETFOCUS and the last
picture shows the DOS prompt instead.

```powershell
rust-dos-lock shared --name mfc42-book -- python fixtures/run.py fixtures/sorry/book.plan.json --setup portable --arg "installed=$drive" --arg "disc=$disc" --exe $exe --work $runs --name book --no-state-cache
```

On `d6671893d`, the portable setup reached all 12 waits and 15 stops.
The board remains active behind Options at the last stop.

| After board (ms) | Picture |
|---|---|
| 15000 | `bfab8c0645f39a5176a866b1c5c4ef21` |
| 20000 | `4ba339f20afd239f3f46beb149253563` |

## Scene: quit

From the book scene, click Quit and then Yes. The game ends at the DOS
prompt either way, so look at the end of the log. It has
`SORRY.EXE ended with exit code 0`. On main at `265f399a9` it has
`SORRY.EXE needs MFC42.DLL's function #6402`.

```powershell
rust-dos-lock shared --name mfc42-quit -- python fixtures/run.py fixtures/sorry/quit.plan.json --setup portable --arg "installed=$drive" --arg "disc=$disc" --exe $exe --work $runs --name quit --no-state-cache
```

## Scene: settings

From the book scene, open Audio & Chat, set Music and Effects to the
middle and click Okay. Open the page again, cancel it and quit. Then
start the game a second time from the prompt, go the same way to its
board, open Audio & Chat there, leave the Game Book and draw a card.

```powershell
rust-dos-lock shared --name mfc42-settings -- python fixtures/run.py fixtures/sorry/settings.plan.json --setup portable --arg "installed=$drive" --arg "disc=$disc" --exe $exe --work $runs --name settings --no-state-cache
```

In the pictures `reopened` and `kept`, Music and Effects are both in the
middle. `kept` is from the second start, so the game read them from the
registry. The last picture has a card beside the deck. On main at
`265f399a9`, Okay ends the game with the message above, and the wait for
the second game's menu fails.

## Scenes: save and load

Follow the book scene on the portable installation, with no files
named SORRYSAVE.0 through SORRYSAVE.9 in the guest C drive root. The
runner uses a fresh overlay. No previous save or guest MFC42.DLL
is required.

```powershell
rust-dos-lock shared --name mfc42-save -- python fixtures/run.py fixtures/sorry/save.plan.json --setup portable --arg "installed=$drive" --arg "disc=$disc" --exe $exe --work $runs --name save --no-state-cache
```

Choose Save Game from Options. Click the first slot and type `test`.
The first key gives focus to the window. The other three append to
the initial slot label. Click Okay to save. Dismiss Game Saved! with
OK and return to the board from Options. Draw the 1 and move a red
pawn from Start. Check the pawn on the track at `moved`. Reopen the
book and choose Load Game. Check that the first slot has the new
label. Select it and click Okay. Look for the second file open,
archive reads and close in the log. On Options, click Okay again.
At `resumed` all four red pawns should be back in Start with the 1
showing. At `next` the same pawn should be back on the track.

The separate load scene starts with no saves. It checks the first
Load Game click without requiring Save Game to work. All ten slots
should be empty. Without the CFile constructor both scenes exit at
MFC42 ordinal 353 as soon as the game tries to list the slots.

```powershell
rust-dos-lock shared --name mfc42-load -- python fixtures/run.py fixtures/sorry/load.plan.json --setup portable --arg "installed=$drive" --arg "disc=$disc" --exe $exe --work $runs --name load --no-state-cache
```
