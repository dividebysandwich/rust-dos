# Warhammer 40,000: Chaos Gate

## Release and setup

The scene starts the game's 1.2 release (the main menu says "v1.2"), the
GOG copy, with GOG's own DLLs taken out of its folder: `DDRAW.DLL`,
`WING32.DLL`, `WSOCK32.DLL` and the other wrappers. The game imports
none of them by name and runs on the built-in Windows' own. No setup
was run, and the registry is the built-in Windows' own: the scene
reaches the menu without the game's registry values.

- `--arg installed=DIR` is a folder with the game's folder, `WH40K`, in
  it. It is C: in the machine, with an overlay, so a run changes nothing
  in it.

`files.json` checks the program the scene starts, the Smacker library
it plays its films with, and the two films the scene plays.

The scene uses `toadforce.conf`: the built-in Windows 98 SE, the
ToadForce drawn in software (checked at every stop), `pentium_ii`,
64 MB. 200000 cycles, from 1999-06-01 12:00:00. There is no CD drive,
and the game doesn't ask for one.

## Scene: intro-menu

    python fixtures/run.py fixtures/chaos-gate/intro-menu.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR

- **What it runs:** `WH40K.EXE`, from `[autoexec]`. The plan presses
  Escape once, at 60 s, which ends the campaign's opening film. There is
  no other input.
- **What it shows:** the publishers' logos to 20 s, a black screen at
  25 s, the opening film from 30 to 60 s, and the main menu from 65 s
  on. In the logos and the film, the game waits for its next frame in a
  loop of `PeekMessageA`, `SetCursor(NULL)` and `timeGetTime`.
- **What it reaches:** that loop, about 590,000 passes a second in the
  film when nothing in it is skipped (#2953). `/api/stats`
  `instructions` counts the instructions the machine ran, and
  `idle_skip.skipped` those the idle detector skipped. The table's
  Instructions column is the runner's own count, which is the same on
  both builds.
- **Audio peaks:** each covers the time since the stop before. They show
  sound from 5 to 65 s and none in the menu, whose music is MS ADPCM
  (below). Equal peaks don't show that the sound is the same.
- **Limits:** the game's sound is MS ADPCM, which it plays only with an
  ACM driver that says it is Microsoft's (#2952). Without one it plays
  the films' Smacker sound and no effects or music.

### Results

Builds: main at df6d0243, and a71d7918 (#2959). One run of each.
`compare.py` finds the machine's results, pictures and audio peaks equal
at all 18 stops, so there is one table. The named answers differ, as
the two builds skip different shares of the same instructions.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Audio peak |
|---|---|---|---|---|
| 5000 | 5000000000 | 469282577 | `1ffcbea8b2d6d3494065cec1e3d8c64d` | 9854 |
| 10000 | 10000000000 | 1441999122 | `93762bd3c4e1430fd0676aec1c4b29f6` | 21016 |
| 15000 | 15000000000 | 2432864632 | `72b30ea8653557b9a98cd1323afbe791` | 18912 |
| 20000 | 20000000000 | 3418191300 | `4e28460c3ca4687cea27c238c7439882` | 27696 |
| 25000 | 25000000000 | 4413328374 | `b51a10493295171c22c46cedc2200d9a` | 22084 |
| 30000 | 30000000000 | 5374919287 | `85c925e2d621bd0b699e58c808e2c80b` | 10358 |
| 35000 | 35000000000 | 6333599205 | `85e894b21bd41ce587941c62f911c620` | 31543 |
| 40000 | 40000000000 | 7292319506 | `0d9b76291b970098acebc694959d7fb1` | 31633 |
| 45000 | 45000000000 | 8251087208 | `9916101b98da5bd250b3594f419d903d` | 31633 |
| 50000 | 50000000000 | 9209784959 | `253b2e5e0f1d6d019dec148a081ff7f1` | 31607 |
| 55000 | 55000000000 | 10173762264 | `761a4d1540034172dcf3b8967742dd9c` | 31634 |
| 60000 | 60000000000 | 11133158406 | `cdda4a6074f53847d03da08cd3d0584e` | 31634 |
| 65000 | 65000000000 | 12132563450 | `e301785a4d64d6d676645daca9da8bd6` | 31630 |
| 70000 | 70000000000 | 13132549800 | `e301785a4d64d6d676645daca9da8bd6` | 0 |
| 75000 | 75000000000 | 14132536150 | `e301785a4d64d6d676645daca9da8bd6` | 0 |
| 80000 | 80000000000 | 15132522500 | `e301785a4d64d6d676645daca9da8bd6` | 0 |
| 85000 | 85000000000 | 16132508850 | `e301785a4d64d6d676645daca9da8bd6` | 0 |
| 90000 | 90000000000 | 17132495200 | `e301785a4d64d6d676645daca9da8bd6` | 0 |

Instructions run (`/api/stats` `instructions`), the rest skipped:

| Stop (ms) | df6d0243 | a71d7918 |
|---|---|---|
| 5000 | 460,419,584 | 213,499,675 |
| 30000 | 5,353,631,659 | 463,778,283 |
| 60000 | 11,114,509,048 | 976,431,187 |
| 65000 | 11,359,826,604 | 1,084,533,664 |
| 90000 | 11,764,528,904 | 1,489,204,676 |

On df6d0243 the logos and the film run nearly every instruction, about
185 million a second, and the idle detector's proofs end at a service
(`failed_by.service`). The menu's loop is skipped on both builds from
65 s on.
