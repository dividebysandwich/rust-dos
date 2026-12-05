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
  Instructions column is the runner's own count.
- **Audio peaks:** each covers the time since the stop before. They show
  sound at every stop from 10 s on: the logos and the film, then the
  menu's music. Equal peaks don't show that the sound is the same.
- **Sound:** the game's effects and music are MS ADPCM. At start it
  looks for an ACM driver whose long name has "Microsoft ADPCM" in it
  and finds the built-in MSACM32's MS ADPCM codec (#2952). With the
  codec found, it creates 18 DirectSound buffers of its own before the
  logos, and the logos and the film run a little later than without it:
  the 5 s stop shows an earlier frame of the logos, and no sound yet.
  Once the Escape at 60 s ends the film, it opens the codec and converts
  its sounds with it: 69 streams, with 207 `acmStreamConvert` calls in
  the log by 90 s.

### Results

Builds: main at 2ec1064b, and 0fffe3e0, the merge of #2954 (the
built-in codecs as ACM drivers). One run of each. `compare.py` finds the
two runs identical at all 18 stops: the machine's results, pictures,
named answers and audio peaks.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Audio peak |
|---|---|---|---|---|
| 5000 | 5000000000 | 477836466 | `5ad97b5b098cf2b63b0d7900ca20ab8b` | 0 |
| 10000 | 10000000000 | 1443780365 | `8ef8a59b0d652e4a34c2ec2ec93643de` | 21016 |
| 15000 | 15000000000 | 2434355827 | `6dac61d40a6100bf7e88721835c6b81e` | 20050 |
| 20000 | 20000000000 | 3419941305 | `f4e537e90025381c9391efd36548a046` | 27651 |
| 25000 | 25000000000 | 4413251997 | `b51a10493295171c22c46cedc2200d9a` | 24273 |
| 30000 | 30000000000 | 5380676164 | `82f7ab73db39d209c269ad6845cf4b7a` | 6357 |
| 35000 | 35000000000 | 6339363018 | `f02350c2d0007d051913c59041c73720` | 31531 |
| 40000 | 40000000000 | 7298082723 | `083d4ffdea51792ab779163a4f81a713` | 31633 |
| 45000 | 45000000000 | 8256844345 | `27bfd35a7588a531f6ab930abc8e4f27` | 31633 |
| 50000 | 50000000000 | 9215551398 | `30f8996c02e0b93c3c35672982ed54d8` | 31609 |
| 55000 | 55000000000 | 10177756799 | `7eb53a4c2ba5c36e6d76df8424b8a59f` | 31633 |
| 60000 | 60000000000 | 11138941153 | `d5c0f542db6214ac25f886eea94c6066` | 31634 |
| 65000 | 65000000000 | 12134665439 | `e301785a4d64d6d676645daca9da8bd6` | 30344 |
| 70000 | 70000000000 | 13133702107 | `e301785a4d64d6d676645daca9da8bd6` | 30585 |
| 75000 | 75000000000 | 14132652439 | `e301785a4d64d6d676645daca9da8bd6` | 29150 |
| 80000 | 80000000000 | 15131689105 | `e301785a4d64d6d676645daca9da8bd6` | 30880 |
| 85000 | 85000000000 | 16130639439 | `e301785a4d64d6d676645daca9da8bd6` | 26605 |
| 90000 | 90000000000 | 17129676107 | `e301785a4d64d6d676645daca9da8bd6` | 31645 |

Instructions run (`/api/stats` `instructions`), the rest skipped:

| Stop (ms) | Instructions run |
|---|---|
| 5000 | 352,386,027 |
| 30000 | 598,709,644 |
| 60000 | 1,101,426,013 |
| 65000 | 1,616,286,393 |
| 90000 | 2,028,552,567 |

The logos, the film and the menu's loop are skipped for the most part.
From 60 to 65 s the menu loads and the game starts to convert its
sounds, and the machine runs about 515 million instructions. In the
menu it runs about 16.5 million a second.
