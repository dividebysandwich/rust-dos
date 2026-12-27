# Jane's WWII Fighters (1998)

## Release and setup

The OEM release displays version 1.03F (Nov 10 1998). Install from
Disc 1 (`WWII_DISC1`) on built-in Windows 98 SE with `D:\SETUP.EXE`.
Choose Full and the default destination and program group. Accept the
desktop shortcuts and skip online registration. Keep the C: folder as
setup leaves it, before the game's first start, so the scene starts
with the game's default settings and keys. `files.json` checks the
installer's `REGISTRY.REG` and requires `ww2.ini`, `ww2keys.txt` and
`AUTOEXEC.BAT` to be absent.

- `--arg installed=DIR` is the C: folder from setup, with
  `Program Files\Jane's Combat Simulations\WWII Fighters` and
  `REGISTRY.REG`. The runner writes through an overlay.
- `--arg disc=FILE` is the original Disc 2 CUE sheet with its BIN
  beside it. It has one `MODE2/2352` track and volume `WWII_DISC2`.
  The runner mounts it read-only as D:.

The scene uses built-in Windows 98 SE with a 16-bit desktop, Voodoo3
with its software renderer, Pentium II, 128 MB and a US keyboard. It
starts at 2000-01-03 12:00:00 with 100000 cycles.

## Scene: Fly Now

```sh
python fixtures/run.py fixtures/janes-wwii-fighters/fly-now.plan.json \
    --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
    --arg installed=DIR --arg disc=FILE
```

The plan starts the installation's Fly Now mission from power-on, as
`WW2.EXE -m fly_now.mis` in `[autoexec]`. Its keys are the game's
defaults: F5 at 65 s switches from the cockpit to the chase camera,
Left held for a second at 75 s banks left, and Escape at 85 s opens
the in-flight map. All input is at fixed times, with no wait for the
mission to load. The scene draws through the built-in `GLIDE2X.DLL`,
which the log's `[W32]` `GLIDE2X` lines show.

The named answers hold `video.voodoo.triangles` and
`video.voodoo.bus_writes` from `/api/status` and `win32_calls.calls`
from `/api/stats`, each a total since power-on. Between the stops at
75 s and 85 s, from the chase view through the bank, the triangle
count rises by 332,228 and the bus writes by 611,377. The 75 s stop
lands 2.96 ms late, at 75.003 s, as an instruction or a call of the
emulator's own code ran past 75 s, so Left goes in and the counts
start there. The runner accepts a stop up to 200 ms late.

### Results

Release build: `43c733ab9e63c2d2ad778375f16efd7efc9860bc`.
The shared Windows executable's XXH3-128 is
`7ac394f3ee3aefc09b555342756d9223`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 65000 | 65000000000 | 5696970762 | `4e8033e2069e5fa268f01ffdda9b125e` | `8241361bf74c38dfbc318d93b01e220e` | 32768 |
| 75000 | 75002959240 | 6464344287 | `ddc628cb8b4baea1334e192b95f60628` | `015cbd52c74ed2b482f97390abbb72d0` | 32768 |
| 85000 | 85000000000 | 7317307291 | `0b8d0fd9576c1782fe697eda90e662ae` | `686ef3ab667474ed766c2d32513685f0` | 32768 |
| 92000 | 92000000000 | 8006529620 | `d7908ba284eaf82cef86866c92e88cf4` | `eb18ac601041f29d693ca21a7c434a43` | 19510 |
