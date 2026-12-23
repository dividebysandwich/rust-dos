# MageSlayer (CD)

## Release and setup

The release is unknown. The game's console says "Version: 0.5". No patch
was applied. `files.json` has the XXH3-128 of the program, its data
file, its two configuration files, three demo files, five film files,
the disc's CUE sheet and all 20 of its tracks.

- `--arg game=DIR` is the C: drive that the disc's own setup installed
  the game to, with the game in `Program Files/MageSlayer`. It was
  copied before the game was first started. The run refuses it if the
  game has saved its settings (`Mage/userdef.cfg`) or a game
  (`Mage/magesv00.sav`), because saved settings can change the video
  mode and the text. The setup ran on the emulator's built-in Windows
  98 SE, and the DirectX setup that it opens at the end was cancelled.
- `--arg disc=FILE` is the disc's CUE sheet, which is D:. Track 1 is
  data (`MODE2/2352`), and the other 19 are audio.

## Scene: demos

    python fixtures/run.py fixtures/mageslayer/demos.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `mageslay` from the prompt. At 16 s the plan skips
  the intro film with Esc, and at 20 s it opens the console. At 22 s it
  types `vid_setmodebydesc "D3D 640x480x16"`. A demo is on the screen at
  28 s, and its fight goes on to the end at 76 s with no more input.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3
  drawn in software (checked at every stop), `pentium_ii`, 64 MB, the
  installed drive as C: with an overlay, and the disc as D:. 200000
  cycles, from 1998-01-01 12:00:00.
- **What it reaches:**
  - Direct3D through execute buffers on the Voodoo3's Direct3D HAL. The
    emulator's log adds up to 42,928 `IDirect3DDevice_Execute` calls and
    390 `IDirect3DTexture_Load` calls. A line such as `x1086 more` stands
    for that many more calls. `video.voodoo.triangles` is 123,446 at 28 s
    and 1,195,478 at 76 s.
  - Palettized (P8) textures. From 28 s on, every texture surface in the
    saved `/api/win32/ddraw` is 8-bit, with `DDPF_PALETTEINDEXED8` in its
    flags (`00000060`) and a palette. At 28 s there are 600 in video
    memory and 416 in system memory, and at 76 s 600 and 561. The log has
    1,978 `Surface_SetPalette` and 1,979 `CreateSurface` calls.
  - A `--trace-3d` file from a play session of this install also has
    draws with the alpha test (GREATER) and SRCALPHA/INVSRCALPHA
    blending. The play session wasn't a run of the plan, whose records
    don't show these states.
  - CD music through MCI. The log has 12 `mciSendCommandA` calls. The
    named answer `audio.cd` is null up to 22 s, and has track 2 playing
    at each stop from 28 s on.
- **Limits:**
  - `compare.py` doesn't compare logs, so count the calls in both runs.
    Of `/api/win32/ddraw`, it compares only `mode`, so compare the
    surfaces in both runs' saved answers.
  - The text at the top of the picture in some stops is garbled, as
    described in #2536. It isn't known whether a real card would draw it
    the same way. If a change fixes it, the pictures change too.
  - The audio peak is 32768 at most stops. It shows that there was sound
    and no more: it says nothing about the CD music alone, and doesn't
    show whether the sound is right.
  - The first four stops have no Direct3D. The one at 3 s is the DOS
    prompt in text mode. Those at 16, 20 and 22 s are the intro, the
    title and the console, in an 8-bit mode.

### Results

Build: main at 42aaf952. The `cargo -v` output saved with the build
shows that cargo compiled all 22 workspace packages, with none `Fresh`,
and that it compiled `src/lib.rs` and `src/main.rs`. It doesn't show the
commit. Two runs gave the same results (`compare.py --repeat`) and the
same numbers of those calls, with the runner at 96d2f7d3, which sets
`RUST_DOS_VOODOO_THREADS` to `0`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 3000 | 3000000005 | 3709 | `49c5cdd1ba5bc61ccb40c9bc6dbc2a0c` | `14f1561f5c3d6e3f334c9866018346fa` | 0 |
| 16000 | 16000000005 | 178917518 | `4f85b6a9b26bf63f6de32b783082ce01` | `881164f421a889c1805a0fbbb2279b77` | 32768 |
| 20000 | 20000000005 | 579720361 | `7249d23b1ee104256e11a104145a35ac` | `47f10a596284c29324c655c32d43a233` | 27136 |
| 22000 | 22000000005 | 808802930 | `ddcc7f7e9c2ada344a21d756e49bf483` | `4ba62a9c3373a1d47fbdd20ec9ec495d` | 28160 |
| 28000 | 28000000000 | 1299105366 | `762c270ecb226ae739c8717fe6bc7dd8` | `65e13458d1c2fafbc536e5f6b8fc3d2c` | 19968 |
| 34000 | 34000000000 | 1810736777 | `b5df1ede55b8d12c3eded5541dfabc96` | `d1ccfdec920ce63d5d1bff7e888a3977` | 32768 |
| 40000 | 40000000005 | 2316380186 | `78a058d5a5433a06199f30d2ffca9d04` | `75dd6244caa5ea48063b982021aa971b` | 27868 |
| 46000 | 46000000000 | 2797330943 | `1db05d3e3f071eaaf90f75088c113ab4` | `2815ae874cb86a1af0ae1205f1202fd5` | 32768 |
| 52000 | 52000000000 | 3453544142 | `b278d9eb1b8f4d32683b457cce9686ff` | `66e8faa3944b7ebebec792c3c6e5435b` | 32768 |
| 58000 | 58000000005 | 4127391093 | `dd50ee714940df3c6fdc2457a2207aa0` | `e9c0065d089d1e95f355524d9e3608df` | 32768 |
| 64000 | 64000000000 | 4789730289 | `6fe586e95ed94f01053110a940db754d` | `8a2850b2c4663b967236c6f164accac3` | 32768 |
| 70000 | 70000000000 | 5392428434 | `0994f06d085454db28e0eff9d868c0c0` | `75d4c26410ee9a4acab44f6805f7622b` | 32768 |
| 76000 | 76000000005 | 6004689283 | `1f737e4d09731464b7e99bff94951be8` | `a6b9e3b399992f6119b67ccb77f06b12` | 32768 |

### On the ToadForce

The `toadforce` setup of `demos.plan.json` runs the scene on the ToadForce,
drawn in software: `toadforce.conf` is `voodoo3.conf` with the ToadForce for
the Voodoo3 and a 16-bit desktop (`windows_color_depth=16`), the Voodoo3's.
Its named answers add `/api/win32/ddraw`'s `copies`. It reaches the
palettized textures that #940 samples in place: at 76 s the branch of #940
had written 335 palettes and made no copy, where its first commit (the
counters alone) had made 390 copies of 5,083,136 bytes. Their pictures,
instruction counts and audio are the same at every stop.
