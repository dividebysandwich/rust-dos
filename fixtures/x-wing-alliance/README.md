# Star Wars: X-Wing Alliance (1999)

English retail CD release, version 1.0, installed using Complete
Installation from disc 1 on built-in Windows 98 SE. Keep the default
destination. Decline the DirectX reinstall and registration. Create
the default pilot in the original launcher. The pilot has not
completed any mission, and the single-player 3D Hardware option is
still set to No. The plan changes that option itself.

- `--arg game=DIR` is the installed C: drive, including its registry.
- `--arg disc1=FILE` is the matching disc 1 ISO, mounted read-only as D:.

## Cargo approach

```sh
python fixtures/run.py fixtures/x-wing-alliance/cargo-approach.plan.json \
    --setup replay --exe RUST-DOS --work WORK --name NAME \
    --arg game=DIR --arg disc1=FILE
```

The plan starts the original launcher, connects a virtual controller,
and skips the opening movies. It turns on single-player 3D Hardware
at 640x480, takes Aeron's Lesson: Transport Operations through the
briefing and hangar, and enters the first area. At 85 s the ship slows
to a stop and targets the first cargo canister. The plan ends before
pickup. It doesn't reach save/load, disc 2 or multiplayer.

The setup uses a Pentium II, 128 MB, built-in Windows 98 SE and a
Voodoo3 with its deterministic software renderer at 150000 cycles.
The game's 3D Hardware option selects Direct3D. Check the runner's
`emulator.log` for `IDirect3DDevice_Execute` and the sustained
`IDirectDraw_GetVerticalBlankStatus` polling at `00506BAE` and
`00506BC6`. The delta in `/api/stats` at `win32_calls.calls` includes
all Win32 calls, including any accounted for by idle skips. Use the
named log entries to confirm that a replay reached the polling path.

The menu clicks use the baseline's emulated times. When testing a
change that moves startup, movie playback or mission loading, check
the stop images before comparing the flight counters.

## Results

Executable commit `538efeea8abf190a3af43bb4e20bd39bddc1a8e7`.
The Windows release executable's XXH3-128 is
`e23b778a5615168010e559342ab52776`.
From 85 to 115 emulated seconds: 1,710,339 Voodoo3 triangles, 891
flips and 89,987,540 total Win32 calls.

| Stop (ms) | Instructions | Picture (XXH3-128) |
|---|---|---|
| 3000 | 138922 | `e7012baa3be395a4d440743dd089dfe1` |
| 9500 | 725722609 | `f5d8184e7fd109dfd3d18584865db886` |
| 25000 | 2438815535 | `b1e5af4503cc97068b714342d8b2a70f` |
| 30400 | 3103094301 | `f0c3aa9c4aab7a2ce5caab09eb13647e` |
| 43500 | 4811391905 | `74fcfcd6b9aa55094c4df2a519352742` |
| 47500 | 5238260756 | `14bf2c59a8b7555d0c7a25c8b3ab539c` |
| 58000 | 6276795095 | `a61cd5f2f5dcb4f1fa4c81f0363ad903` |
| 66500 | 7512218087 | `ff23060a240b5d424134732987d1bf57` |
| 72500 | 8399331652 | `5f645d1ff9bf9ea58ceee5fe5e246623` |
| 85000 | 10254683288 | `59abb50f9a5db0be2028e3a73929d493` |
| 95000 | 11735589749 | `d0b96f793c721537e845af6c2cb4e470` |
| 115000 | 14698668854 | `ff8da4dd4a027882d1a8b063d7e2542c` |
