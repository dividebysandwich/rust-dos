# MechWarrior 4: Mercenaries (USA, 2002)

## Release and setup

The 2002 US retail two-CD release by Microsoft, Cyberlore Studios and FASA
Interactive (`MW4Mercs.exe` version 50.6.9.3002, 344,863 bytes; no official
patch on either disc). Disc 1's `SETUP.EXE` (Express Install, swapping to
Disc 2) installed it on the emulator's built-in Windows 98 SE into
`C:\Program Files\Microsoft Games\Mechwarrior Mercenaries`, registering the
four bundled TrueType fonts (`ABAEXBC.TTF`, `ARLRDBD.TTF`, `MICROSBE.TTF`,
`verdref.ttf`) under `HKLM\Software\Microsoft\Windows\CurrentVersion\Fonts`.
`files.json` has the XXH3-128 of `MW4Mercs.exe`, `MW4MERCS.ICD`,
`MW4Stats.dll`, `autoconfig_MERCS.exe`, `MissionLang_MERCS.dll`,
`ScriptStrings_MERCS.dll`, the standalone DLLs in the game folder
(`drvmgt.dll`, `Cdac14ba.dll`, `dplayerx.dll`, `clcd16.dll`, `clcd32.dll`),
`REGISTRY.REG`, the four installed TrueType fonts under `WINDOWS/FONTS/`,
and Disc 1's `.cue`/`.bin`.

- `--arg game=DIR` is the installed C: drive folder containing Windows'
  files (`REGISTRY.REG`, `WINDOWS/FONTS/*.ttf`) and the game under
  `Program Files/Microsoft Games/Mechwarrior Mercenaries`. The run mounts
  it with an overlay so the install stays unchanged.
- `--arg disc=FILE` is Disc 1's `.cue` sheet (with its `.bin` beside it),
  mounted read-only as D:.

## Scene: instant-action

    python fixtures/run.py fixtures/mechwarrior-4-mercenaries/instant-action.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `MW4MERCS.EXE` from `[autoexec]`. It waits for the
  Configuration Utility (`config`) and clicks Continue, waits for the EULA
  (`eula`) and clicks Accept, presses Escape during the intro film and waits
  for the Roster screen (`roster`), clicks New and Wolf's Dragoons twice,
  waits for the Join Regiment dialog (`join`), enters pilot `Test` and
  company `RustLance`, waits for the populated profile (`profile`), clicks
  START to enter the Main Menu, opens Instant Action (`ia`), clicks LAUNCH
  on `Eaton - Merc Alley` (Day, Regular), watches the desert drop-in (`drop`)
  into the cockpit (`cockpit`), throttles to full (`9`), targets (`r`),
  fires (`space`), and stops at `combat` (64 kph, Nav Alpha 1875).
- **Setup:** `voodoo3.conf`: built-in Windows 98 SE with an 800x600 desktop,
  a Voodoo 3 drawn in software (`video.voodoo.opengl` false), `pentium_ii`,
  128 MB, the installed drive as C: with an overlay, and Disc 1 as D:.
  200000 cycles, start time `2002-11-01 12:00:00`, `click_settle_ms: 50`.
- **What it reaches:** SafeDisc startup (`MW4MERCS.ICD`), Direct3D 7 on
  Voodoo 3 HAL, GameOS audio/input/UI, TrueType HUD rendering, desert
  terrain, fog, skybox, mech movement and weapon firing. Up to the final
  stop (`combat`, `ia+42000`, 90.57 s emulated time): 11,198,307,004
  instructions, 4,051 flips, 4,513,850 triangles, and audio peak 32768.
- **Limits:** software Voodoo 3 only; Campaign mode, MechLab, Training,
  multiplayer and ToadForce are not covered by this plan. The Roster
  emblem animation after selecting Wolf's Dragoons (between `roster-new`
  and `join`: frame hashes differed across `roster+5500` and `roster+7000`)
  and the Main Menu's live 3D mech background (between `profile` and `ia`)
  are continuously animated, so those clicks use `after` offsets rather
  than static `wait_frame` hashes.

### Results

Build: main at 0dd64c1e0 (XXH3-128 of the program
`828372f07916b2bbdb6fc91af39f7d9e`), setup `voodoo3`, one run from
power-on with `--no-state-cache`. Picture and Named answers are XXH3-128
hashes from `fixtures/compare.py --table`.

Two changes of the built-in Windows, each as on Windows 98 SE, show in the
pictures that are waited for, and builds before them stop there: in
`config` the focused Reset Defaults has the border of a default button
(#5177), and in `eula` the text asks for Arial Narrow and gets Arial
(#5194).

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000000 | 444773374 | none | `a84702da539d5dd73d6d5021342199e0` | 0 |
| config+1000 | 11260000000 | 1572650397 | `816ab596ab939f81181302c8d4eb2239` | `6dc34ef25992a5b57a9c289128a87594` | 0 |
| eula+1000 | 12600000005 | 1639383381 | `b65fe13b05e7365c21ac380424159549` | `fe66e02c8865e37eab8a4c0e6d37c541` | 0 |
| eula+10000 | 21600119205 | 1793373176 | `d61524ae0fc2b5ec895863f568fb0489` | `ab7d35e6dcb5254d94d05782ab5186a2` | 22128 |
| roster+1000 | 23540000005 | 1994223776 | `3800dc629c4d239d4cb436a53af9ff92` | `8945cf777d5e3f42d95513c8f80ab7bd` | 3800 |
| roster-new+1000 | 25140000005 | 2038141941 | none | `f20d92c8dbb57be33fb7412918f53a2e` | 22071 |
| roster-new+4000 | 28140000005 | 2290262175 | none | `10774e640675d1ddc7b34473a15b65bb` | 19710 |
| join+1000 | 32120000005 | 2573911861 | `405fbb9b5b222993e9efcd869183f258` | `bb9ef83c1040bd91434f4b340453908f` | 0 |
| profile+1000 | 40080000005 | 3061049230 | `ed1f872bfc14e9f26501179c2cbce212` | `48e3b5a52ea41a278e9ceecda3cdf817` | 27358 |
| profile+8000 | 47080000005 | 3332682119 | `b027163b7a27b429b7fae6c60d862497` | `4afc048e83016ac14650355b6ed12080` | 24578 |
| ia+1000 | 49570000005 | 3633881451 | `18c0b343f24be466ed9303d126768d57` | `51d7f7c57cb501d85171f43bbd06858e` | 24384 |
| ia+18000 | 66570000000 | 6724130197 | `7b79d3891e3a93df9c585ab06da169d7` | `2f3f67ba30d8537a41d03449592a1f7e` | 32768 |
| ia+33000 | 81570000000 | 9464767653 | `15a04112540ddea2bd5d5f3ba4925d73` | `8cf2456c9aee1ad7dad9e0ffde583368` | 32767 |
| ia+40000 | 88570000000 | 10813440391 | `eba119dee49ffab8ed850359ca51e25b` | `b146efbab43f594e7e5892561b6ab8ea` | 32768 |
| ia+42000 | 90570000000 | 11198307004 | `0fca60347f8ee37badaa3f68e3d1f645` | `4d43073840db66d3d2726a756ca4cd43` | 30726 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| config | wait_frame | 10260000000 | 1372653247 | 5250 |
| eula | wait_frame | 11600000005 | 1639339117 | 130 |
| roster | wait_frame | 22540000005 | 1968244711 | 760 |
| roster-new | wait_frame | 24140000000 | 2011221187 | 339 |
| join | wait_frame | 31120000000 | 2502247902 | 2719 |
| profile | wait_frame | 39080000005 | 2999159126 | 5280 |
| ia | wait_frame | 48570000000 | 3559806601 | 1170 |
