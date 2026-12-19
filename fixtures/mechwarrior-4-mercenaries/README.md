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
and Disc 1's `.cue`/`.bin`.

- `--arg game=DIR` is that C: drive. The run puts an overlay on it.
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
  stop (`combat`, 91.98 s emulated time): 11,235,060,217 instructions,
  4,153 flips, 4,582,408 triangles, and audio peak 32767.
- **Limits:** software Voodoo 3 only; requires PR #4661 (`MSVCRT.isleadbyte`,
  VMM `Out_Debug_String`, P6 `CR4.PCE`) and PR #4668 (seeded
  `HKLM\Software\Microsoft\Windows\CurrentVersion\Fonts` at install time).
  Campaign mode, MechLab, Training, multiplayer and ToadForce are not
  covered by this plan.

### Results

Build: local release build `4c4bad1bb` (`origin/main` `c7c61d1b4` + PR #4661
`4487090de` + PR #4668 `cb4667f68`), setup `voodoo3`, run from power-on
with `--no-state-cache`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000000 | 446153706 | none | `83bebc94f100df48946e2f4d1066936b` | 0 |
| config+1000 | 11230000000 | 1567915372 | `26a8689538abeaf04dccdfb0ce33095e` | `f5d930e29d3c3dd79913afc4a1b2a083` | 0 |
| eula+1000 | 12590000005 | 1638454584 | `17a4b18affa84da9500d9506c60cc905` | `cbb5bedb78bc504a7c65098e806f0fa2` | 0 |
| eula+10000 | 21600120095 | 1792498278 | `432b0bf2308c489d321ced4e3e6f9922` | `f1a5a2ed3380da1f74b87b4244a53277` | 22128 |
| roster+1000 | 23540000005 | 1993295831 | `3800dc629c4d239d4cb436a53af9ff92` | `6adda4fa7dcf424a8022db2d7cb1da05` | 20079 |
| roster+4000 | 26540000005 | 2074173549 | none | `7f6ca56f147f926cd1bff10eadbff26e` | 27818 |
| roster+7000 | 29540000005 | 2326203175 | none | `7b4c5c31ff16359a44f5727ec2d79943` | 18492 |
| join+1000 | 33530000005 | 2610508082 | `405fbb9b5b222993e9efcd869183f258` | `628d6874c0d6e71a4ca627ffd3e61f10` | 0 |
| profile+1000 | 41490000005 | 3096940470 | `ed1f872bfc14e9f26501179c2cbce212` | `ca63e54268f29cdc20949d638cc8787f` | 18735 |
| profile+8000 | 48490000005 | 3368553050 | `b027163b7a27b429b7fae6c60d862497` | `90dd32cf58e97a9813d4ec06d4160da7` | 19402 |
| ia+1000 | 50980000005 | 3669728546 | `18c0b343f24be466ed9303d126768d57` | `f119d5aebb8bb57d5bf67045f8a642dc` | 23590 |
| ia+18000 | 67980000000 | 6760657315 | `56a6474428ec47a236fc51a5e1b7312a` | `8dfa6a059690eefb338331d9c8128c72` | 32768 |
| ia+33000 | 82980000000 | 9501079742 | `9ff0f6504c1435c85adf82a71b8403e5` | `6a28d823b3df7ef637e6197e0da7b60a` | 32767 |
| ia+40000 | 89980000000 | 10848978641 | `dec432cdbaab89afa500323431642364` | `5fcc96db7c7b91c870d41016d081176c` | 32768 |
| ia+42000 | 91980000000 | 11235060217 | `d8fa3b87dc70ecf1773510169eb31830` | `6a51230a169ef89429499a84288ca088` | 32767 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| config | wait_frame | 10230000000 | 1367918072 | 5220 |
| eula | wait_frame | 11590000005 | 1638410318 | 150 |
| roster | wait_frame | 22540000005 | 1967383357 | 760 |
| join | wait_frame | 32530000000 | 2539022094 | 2720 |
| profile | wait_frame | 40490000005 | 3035121267 | 5280 |
| ia | wait_frame | 49980000000 | 3595831940 | 1163 |
