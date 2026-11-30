# MageSlayer (CD)

## Release and setup

The release is unknown. The game's console says "Version: 0.5". No patch
was applied. The XXH3-128 of the program, its data file, its two
configuration files, the disc's CUE sheet and all 20 of its tracks are
in `files.json`.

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
  - Palettized textures. The log has 1,978 `Surface_SetPalette` and
    1,979 `CreateSurface` calls, without the surfaces' formats. A
    `--trace-3d` file from a play session of this install lists them:
    every texture surface that the game made was P8. To check a run of
    the plan, look for textures with 8 bits a pixel and a `palette` in
    `/api/win32/ddraw`.
  - CD music through MCI. The log has 12 `mciSendCommandA` calls. In the
    saved `/api/status`, `audio.cd` has track 2 playing from 28 s on,
    and doesn't exist at 22 s. It isn't one of the named answers, since
    a value that isn't there counts as a difference.
- **Limits:**
  - `compare.py` doesn't compare logs, so count the calls in both runs.
  - The text at the top of the picture in some stops is garbled, as
    described in #2536. It isn't known whether a real card would draw it
    the same way. If a change fixes it, the pictures change too.
  - The audio peak is 32768 at most stops. It shows that there was sound
    and no more: it says nothing about the CD music alone, and doesn't
    show whether the sound is right.
  - The first 22 s are the intro, the title and the console, in an 8-bit
    mode without Direct3D.

### Results

Build: main at 42aaf952. The `cargo -v` output saved with the build
shows that cargo compiled all 22 workspace packages from a checkout of
that commit, with none `Fresh`, and that it compiled `src/lib.rs` and
`src/main.rs`. Two runs gave the same results (`compare.py --repeat`)
and the same numbers of those calls. The branch was at 403b50dd for
both runs, and the runner's last change is fd7d6529. The runner sets
`RUST_DOS_VOODOO_THREADS` to `0`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 3000 | 3000000005 | 3709 | `49c5cdd1ba5bc61ccb40c9bc6dbc2a0c` | `81f3dba8b6cd7199295b64aa234e5276` | 0 |
| 16000 | 16000000005 | 178917518 | `4f85b6a9b26bf63f6de32b783082ce01` | `60b8346a2a59215b3f4c991e6a309c3e` | 32768 |
| 20000 | 20000000005 | 579720361 | `7249d23b1ee104256e11a104145a35ac` | `68a716678e59d0f92d781d9d8bafe920` | 27136 |
| 22000 | 22000000005 | 808802930 | `ddcc7f7e9c2ada344a21d756e49bf483` | `bac1d2d49a11acd427547cbfe1eb6a30` | 28160 |
| 28000 | 28000000000 | 1299105366 | `762c270ecb226ae739c8717fe6bc7dd8` | `5d12b42f590a69e3e8a30e3be62c729d` | 19968 |
| 34000 | 34000000000 | 1810736777 | `b5df1ede55b8d12c3eded5541dfabc96` | `9075c4d5a8feed0dd822c622cef33486` | 32768 |
| 40000 | 40000000005 | 2316380186 | `78a058d5a5433a06199f30d2ffca9d04` | `577ff35cc7c5f8ababd455dd13f9f842` | 27868 |
| 46000 | 46000000000 | 2797330943 | `1db05d3e3f071eaaf90f75088c113ab4` | `43c6b8f775b564a8a157c432f788bb85` | 32768 |
| 52000 | 52000000000 | 3453544142 | `b278d9eb1b8f4d32683b457cce9686ff` | `7e7e977ee521e84fb237dbb1ab241701` | 32768 |
| 58000 | 58000000005 | 4127391093 | `dd50ee714940df3c6fdc2457a2207aa0` | `65d1358195f02c3932e3b82395c63247` | 32768 |
| 64000 | 64000000000 | 4789730289 | `6fe586e95ed94f01053110a940db754d` | `69d8b267bf2a2bf0842e5b9a9699da84` | 32768 |
| 70000 | 70000000000 | 5392428434 | `0994f06d085454db28e0eff9d868c0c0` | `941c49be182c20ef2c0631a8ab0879a3` | 32768 |
| 76000 | 76000000005 | 6004689283 | `1f737e4d09731464b7e99bff94951be8` | `10be613b2994dd148724deca33b9bee7` | 32768 |
