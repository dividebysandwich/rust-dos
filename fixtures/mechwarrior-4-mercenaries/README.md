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
  stop (`combat`, `ia+42000`, 90.57 s emulated time): 11,192,173,624
  instructions, 4,065 flips, 4,539,371 triangles, and audio peak 32767.
- **Limits:** software Voodoo 3 only; Campaign mode, MechLab, Training,
  multiplayer and ToadForce are not covered by this plan. The Roster
  emblem animation after selecting Wolf's Dragoons (between `roster-new`
  and `join`: frame hashes differed across `roster+5500` and `roster+7000`)
  and the Main Menu's live 3D mech background (between `profile` and `ia`)
  are continuously animated, so those clicks use `after` offsets rather
  than static `wait_frame` hashes.

### Results

The plan waits for main's frames at 0dd64c1e0 in `config`, where the
focused Reset Defaults has the border of a default button (#5177), and in
`eula`, whose text asks for Arial Narrow and gets Arial (#5194), as on
Windows 98 SE. The tables are an older build's, which drew both otherwise:

Build: `origin/main` release build `fa02a7e75`
(`fa02a7e756a7a97d2b935b6bdcee453fc96c77a9`), built with
`cargo build --release --bin rust-dos` (XXH3-128
`19b91f1dfe37a18b8840da610bddb362`), setup `voodoo3`, run from power-on
with `--no-state-cache`. Picture and Named answers are XXH3-128 hashes
from `fixtures/compare.py --table`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000000 | 446153706 | none | `83bebc94f100df48946e2f4d1066936b` | 0 |
| config+1000 | 11230000000 | 1567915372 | `26a8689538abeaf04dccdfb0ce33095e` | `f5d930e29d3c3dd79913afc4a1b2a083` | 0 |
| eula+1000 | 12590000005 | 1638454584 | `17a4b18affa84da9500d9506c60cc905` | `cbb5bedb78bc504a7c65098e806f0fa2` | 0 |
| eula+10000 | 21600120095 | 1792498278 | `432b0bf2308c489d321ced4e3e6f9922` | `f1a5a2ed3380da1f74b87b4244a53277` | 22128 |
| roster+1000 | 23540000005 | 1993295831 | `3800dc629c4d239d4cb436a53af9ff92` | `6adda4fa7dcf424a8022db2d7cb1da05` | 20079 |
| roster-new+1000 | 25140000005 | 2037100364 | none | `14794cd4859ba7d25c66dec67ddabe65` | 27818 |
| roster-new+4000 | 28140000005 | 2289130521 | none | `1ab5d26fa41bebd925dc5bdfdd12745c` | 18685 |
| join+1000 | 32120000005 | 2572621347 | `405fbb9b5b222993e9efcd869183f258` | `18e945be25f83e9fb8ea849ff4dfaa77` | 0 |
| profile+1000 | 40080000005 | 3059396941 | `ed1f872bfc14e9f26501179c2cbce212` | `be6ffc5d70291cfd3e4c3836649a9070` | 26815 |
| profile+8000 | 47080000005 | 3331007199 | `b027163b7a27b429b7fae6c60d862497` | `2de612ec03cab45f968cec8b19952dff` | 24097 |
| ia+1000 | 49570000005 | 3632187031 | `18c0b343f24be466ed9303d126768d57` | `a1292bc240dfb78a47406820549c4e2c` | 16961 |
| ia+18000 | 66570000000 | 6722944973 | `a8ac235fc88f99401a9877fed464b121` | `235739a3ce9a6a719620b8620baba37c` | 32768 |
| ia+33000 | 81570000000 | 9463370509 | `1d0b8a3dd7c76061e01899ab0703ec33` | `534042f6430263ce9d256504629f2096` | 32767 |
| ia+40000 | 88570000000 | 10808779917 | `f649dd985c44f05450415166f16315fe` | `13de6a9b0a54a06915d9061d4f456dca` | 32767 |
| ia+42000 | 90570000000 | 11192173624 | `a8ae5b07237e2b69ce8740e7251189eb` | `19f1baa0c5bfe6258dd4bd63b1176df9` | 32767 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| config | wait_frame | 10230000000 | 1367918072 | 5220 |
| eula | wait_frame | 11590000005 | 1638410318 | 150 |
| roster | wait_frame | 22540000005 | 1967383357 | 760 |
| roster-new | wait_frame | 24140000000 | 2010248236 | 339 |
| join | wait_frame | 31120000000 | 2501039146 | 2719 |
| profile | wait_frame | 39080000005 | 2997509434 | 5280 |
| ia | wait_frame | 48570000000 | 3558135093 | 1170 |
