# Shipwreckers! (CD)

## Release and setup

The 1997 CD release by Psygnosis, English. The game's own version is
unknown, and no patch is applied. The disc's `SETUP` installed it on the
emulator's built-in Windows 98 SE (Typical, the default folder), into
`C:\Program Files\Psygnosis\Shipwreckers!`. The setup has no licence page
and asks for no key. `files.json` has the XXH3-128 of `Sw.exe`, of
`s3detdll.dll`, which `Sw.exe` loads at every start to look for an S3
card, of `sw.cfg` and the three `RES` files as the setup wrote them, of
the `REGISTRY.REG` that the setup left at the root of C:, and of the
disc's CUE sheet and all 31 of its tracks.

- `--arg game=DIR` is that C: drive, as the setup left it, before the
  game was first started. The run puts an overlay on it.
- `--arg disc=FILE` is the disc's CUE sheet, which is D:. The game reads
  its films from it.

## Scene: harbour

    python fixtures/run.py fixtures/shipwreckers/harbour.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `SW` from `[autoexec]`. Esc at 6, 10 and 14 s skips
  the Psygnosis, Dolby and opening films, which the game plays at 320 by
  480. After the last Esc the plan waits for the menu's 640 by 480 mode
  (`menu`), and presses Enter 3 s later (1 Player) and again at
  `menu`+6 s (Start Game, on the map). Level 1, the harbour, is on the
  screen at `menu`+8 s. At `menu`+14 s the plan holds Up (forward) for
  6 s, then Right for 1 s, then Up again for 6 s, with a press of Ctrl
  (fire) at `menu`+21 s. The last stop is at `menu`+30 s.
- **Setup:** `voodoo3.conf`: the built-in Windows 98 SE, a Voodoo3
  drawn in software (checked at every stop), `pentium_ii`, 64 MB, the
  installed drive as C: with an overlay, and the disc as D:. 150000
  cycles, from 1997-12-01 12:00:00.
- **What it reaches:**
  - Direct3D through execute buffers (Direct3D 1) on the Voodoo3's
    Direct3D HAL. The emulator's log adds up to 3,606
    `IDirect3DDevice_Execute` calls, 76 `IDirect3DTexture_Load` calls
    and 4,266 `Surface_Flip` calls by `menu`+30 s. A line such as `x57
    more` stands for that many more calls. `video.voodoo.triangles` is
    171,948 at `menu`+3 s (the menu draws with Direct3D too) and 948,629
    at `menu`+30 s. These counts are main's at a228473d. On main at
    3ce399dde the log has 3,367 `Execute` calls, 76 `Texture_Load` calls
    and 4,204 `Surface_Flip` calls, and the triangles are 109,925 at
    `menu`+3 s and 878,351 at `menu`+30 s.
  - Flat shading and color keys in the execute buffers. A `--trace-3d`
    file of a play session of this install, at `cycles=auto` and not a
    run of the plan, counts `SHADEMODE` set to `FLAT` 4,121,245 times
    and to `GOURAUD` 552,787 times, and `COLORKEYENABLE` set to 1
    1,028,513 times. Its draws blend with `SRCALPHA`/`INVSRCALPHA` and
    `ONE`/`ONE`, with no Z buffer (`ZENABLE` `FALSE`). `TEXTUREMAG` and
    `TEXTUREMIN` are each set to `LINEAR` 3,590,520 times and to
    `NEAREST` 437,318 times. The plan's records don't show these states.
  - Buffered DirectInput. The game makes two devices, gives each a
    buffer (`DID_SetProperty` with property 1, `DIPROP_BUFFERSIZE`) and
    reads them with `DID_GetDeviceData`: 2,116 calls in the log at
    a228473d, and 2,056 at 3ce399dde. The plan's keys after the films
    reach the game: the shots show the menu, the map and the ship's
    moves.
- **Limits:** the level isn't played to its end, and nothing is saved
  or loaded. The input on the level comes at fixed times after `menu`,
  since the level's start shows no change of mode. The level is up at
  `menu`+8 s, so a build that loads it up to 6 s slower still gets the
  input in the level. The shot at `menu`+14 s shows whether it was up.

### Results

Builds: main at 3ce399dde and the branch of #3226 at 174f85616, release
builds, with the runner at 99061c99f, which sets
`RUST_DOS_VOODOO_THREADS` to `0`. The two runs gave the same results.
Main at a228473d, the build the scene was recorded with, gave the same
pictures at 6 s, `menu`+6 s and `menu`+14 s and other instruction
counts at every stop. The pictures show the first film at 6 s, the menu
at `menu`+3 s, the map at `menu`+6 s, the ship in the harbour at
`menu`+14 s, and the ship sailing at `menu`+20, +27 and +30 s.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 6000 | 6000000003 | 868298786 | `052c2786416dfe71d14a71c4cdc89a2c` | `208d06250aa32cd65da494346ccfebb2` | 12462 |
| 10000 | 10000000003 | 1441683768 | none | `4498cad9197425ab4aef3a1297236e34` | 16465 |
| 14000 | 14000000003 | 2021917966 | none | `a91cd19267a3b4394b54cf250a4f3d7d` | 10563 |
| menu+3000 | 17080000003 | 2392677481 | `ec28586ee7e7bb9421276ad2c9b97e3a` | `ea5e7fbcc63f462863e406792dafb0b0` | 6716 |
| menu+6000 | 20080594750 | 2404912984 | `fcea6e15fcdebcd606e49b190d498da7` | `eaf996d211b408f08b03e51fe401f537` | 6359 |
| menu+14000 | 28080000003 | 3580050877 | `92d619d4448187456734a3823c6c6eb1` | `69f24987be6294e514c46b9766ac6305` | 7774 |
| menu+20000 | 34080000003 | 4471839457 | `9103fdfa43d0d8ce63edad19ca6e06c1` | `52c5f59d4c196d1392549a26c05d1c70` | 13543 |
| menu+21000 | 35080000003 | 4620465627 | none | `1c9cab5951ba1fe8eaa2ee50ec671694` | 8756 |
| menu+21300 | 35380000003 | 4665052163 | none | `36e47aa1ddbebdab142765517963e320` | 7597 |
| menu+27000 | 41080000003 | 5511910889 | `f28d4a813dd8b24e1914b87353db96fd` | `d25938140dfc623f655988dbf1e6951b` | 10088 |
| menu+30000 | 44080000003 | 5956428487 | `ed9fa576956a424fa968d15e25eb6aef` | `8aa457ea27a1d4095d6023a455ca047d` | 9399 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| menu | wait_mode | 14080000003 | 2026515797 | 0 |

### On the ToadForce

The `toadforce` setup of `harbour.plan.json` runs the scene on the
ToadForce, drawn in software: `toadforce.conf` is `voodoo3.conf` with the
ToadForce for the Voodoo3 and a 16-bit desktop (`windows_color_depth=16`),
the Voodoo3's. Its named answers add `/api/win32/ddraw`'s `copies`. It
doesn't reach #940's change: the HAL makes no copy and writes no palette
there, and the two runs give the same results.
