# Blade Runner

## Release and setup

The 1997 release on four CDs (Westwood Studios, Virgin Interactive),
installed by the first CD's own setup on the built-in Windows 98 SE with
the minimum installation. No patch for it is in the R2 patches bucket or
on the CDs. `files.json` gives the XXH3-128 of the game's files on the
hard disk and of the first CD's CUE sheet and image, and has the `SAVE`
folder as absent: the game makes it at the first save.

- `--arg installed=DIR` is the folder the setup installed to C:, with
  `WESTWOOD\BLADE` and the `REGISTRY.REG` of the built-in Windows that ran
  the setup. It is C: in the machine, with an overlay.
- `--arg disc1=CUE` is the first CD's CUE sheet, in drive D:.

The scene uses `voodoo3.conf`: the built-in Windows 98 SE, a Voodoo 3
drawn in software, a Pentium II and 128 MB, with `[autoexec]` starting
`BLADE.EXE`. 200000 cycles, from 1998-06-01 12:00:00. The game draws in
software at 640x480 and 16 bits through DirectDraw. The named answers are
the running program and the instruction count, and each stop saves the
sound's peak.

Every picture of the game moves (rain, lights, the lamps of its menus), so
the plan's stops are at fixed times and it waits for no picture. A build
that changes when the game's films end plays the steps at other moments:
look at the pictures.

## Scene: save-load

    python fixtures/run.py fixtures/blade-runner/save-load.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc1=CUE

- **What it runs:** `BLADE.EXE` from power-on. Escape skips the credits,
  the title, the prologue and the flight over the city. The game starts
  outside Runciter's shop ("runciter", 27 s). Escape opens the KIA, and the
  plan saves the game as TESTONE ("saved", 37 s: the street again). A click
  on the door walks McCoy into the shop ("inside"), where he talks to
  Runciter ("talk"). Escape, Load Game and TESTONE bring back the street
  ("loaded", 77 s), and a click walks McCoy across it ("walk").
- **What it reaches:** the game's VQA films with their sound, its scenes of
  film and voxel actors, DirectSound's mixing of music, rain and speech,
  the KIA's screens, and the save folder made with CreateDirectoryExA.
- **Limits:** the first act's start only. It changes no CD, fires no gun
  and uses no Esper.
- **Results** (`compare.py --table`), of the commit that adds this scene.
  Two runs were identical. Without CreateDirectoryExA the game ends as it
  saves: at 407b0836c the stops up to 33 s are the same, and from 37 s on
  the picture is the DOS prompt.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 3000 | 3000000000 | 595632289 | `8b012d1976666d65a6156ab21bdb3c2b` | `ce255c2f5f4c613b4cb0ec6492ebabdb` | 10301 |
| 6000 | 6000000000 | 1194993567 | `693ba9de6d83975646de7e412039d495` | `8f0084a65f2074d34b6637068c0a4fee` | 19981 |
| 9000 | 9000000000 | 1793870920 | `723103026658bec524c62380870bad88` | `f8c092a7a701d8690ec9893cdbfc24b6` | 5412 |
| 12000 | 12000000000 | 2384189355 | `56cf83aaf0c30fb52f34b6c7a762469a` | `36846ed7bbb880c90baa1253b066417f` | 15030 |
| 27000 | 27000000000 | 5189228029 | `10c3b8add2811499d70e3dfedf3a0173` | `411e7d63ef903c14d1868376a572a137` | 19298 |
| 29000 | 29000000000 | 5548408925 | `8e8077055eebb39835b1feb42677eb84` | `a26eac6447487c77badf16d64485e0ec` | 1629 |
| 31000 | 31000000000 | 5902545633 | `8efc410881e5c7ff3ff9f4bfa91a0383` | `8ab11caf60c3ae9d5e47057390fe03ab` | 18211 |
| 33000 | 33000000000 | 6255943211 | `f9422cf3de1f4418d7a9f2320725d43d` | `aba7506d290f84d9e08eb8627a9abd27` | 805 |
| 37000 | 37000000000 | 7003038873 | `d15083507b559c2a081c051faf40421e` | `c78b8030cc1336ea7623cc22b58654b4` | 3916 |
| 46000 | 46000000000 | 8676902656 | `ec4e265c847bac0730339d0de06dfe26` | `5a1e0246c8f239172decdc540b328c43` | 4604 |
| 66000 | 66000000210 | 12304916149 | `8ef8c3030f3cec299f84f615728dec11` | `1d20dee8f869d2db68bb293e5fd7e8bb` | 19987 |
| 68000 | 68000000000 | 12663983013 | `525e0a7613b40cd70fdff3aefbfd46ac` | `0d94d1dc1e4600a94a6ecb0933225e5a` | 5178 |
| 70000 | 70000000000 | 13027202050 | `5edfe9b9a1acc08d68313fce36b2ce32` | `f94a3f79cab69eaa2de3a2c7827a40b3` | 16896 |
| 77000 | 77000000000 | 14336116908 | `dc4d2abd4ce096c4a816735a51cdbe2d` | `5331ef41769820db96333774544af467` | 4471 |
| 80000 | 80000000315 | 14893935063 | `65ca71fb579be644d8f7af75de2e5b43` | `8296045893909334ff9ff14a85083cbe` | 2935 |
