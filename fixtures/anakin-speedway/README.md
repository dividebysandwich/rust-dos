# Star Wars: Anakin's Speedway

## Startup and Tatooine

Use the original `ANAKIN_S_SPEEDWAY` CD, version 1.0, with a Typical
install in built-in Windows 98 SE, made on
`00cebe3105511fbcb7792756a5cf697e7a5b1c82`. Keep the default
destination and leave DirectX reinstallation unchecked. Stop setup
before starting the game. Pass that C: directory as `game` and the
original ISO as `disc`. The runner overlays C: and mounts D: read-only.
`startup.files.json` checks the game's files, the `REGISTRY.REG` that
setup wrote (the game reads `HKEY_LOCAL_MACHINE` values at startup),
and that C: has no `WINDOWS\SYSTEM\DSOUND.VXD` of its own.

    python fixtures/run.py fixtures/anakin-speedway/startup.plan.json \
        --setup voodoo3-startup --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

It starts `Anakin's Speedway.exe` directly. After the intro, a click
at 30 s leaves the title for the Tatooine track, and `2` is pressed
there at 45 s. At 60 s the track shows the same picture with the fuel
gauge lit. The setup is built-in Windows 98 SE, a Voodoo3 drawn in
software (checked at every stop), Pentium II, 64 MB, 120,000 cycles
and a start time of `1999-12-13 12:00:00`.

The input is sent at the same emulated times on both builds. A wait for
the title would time out on the build that stops at the error.

On `00cebe3105511fbcb7792756a5cf697e7a5b1c82` (main), every stop shows
the DirectX 7 error, the click misses its OK button, and there is no
sound. On `0ef4a0c30bdddd52a451b471dc9b137493ddc4ab` the 30 s stop
shows the title, the 45 s and 60 s stops show the track, and every
stop has sound. `compare.py --table` gives the expected results:

`00cebe310`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 3000 | 3000000008 | 49936 | `0a11ea8e36a5f98a05d2943457d1665a` | `8b8d75e87ab0d66554054e2ea2be5153` | 0 |
| 13000 | 13000000008 | 73030 | `0a11ea8e36a5f98a05d2943457d1665a` | `8b8d75e87ab0d66554054e2ea2be5153` | 0 |
| 30000 | 30000000008 | 112298 | `0a11ea8e36a5f98a05d2943457d1665a` | `8b8d75e87ab0d66554054e2ea2be5153` | 0 |
| 45000 | 45000000008 | 146939 | `cc1b13d00060d78d7780214be98b1f5b` | `8b8d75e87ab0d66554054e2ea2be5153` | 0 |
| 60000 | 60000000008 | 181708 | `cc1b13d00060d78d7780214be98b1f5b` | `8b8d75e87ab0d66554054e2ea2be5153` | 0 |

`0ef4a0c30`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 3000 | 3000000000 | 313382389 | `88e036cf5da69f3c3aea21bf74e0f4f0` | `8b8d75e87ab0d66554054e2ea2be5153` | 16377 |
| 13000 | 13000000000 | 1399134248 | `c7689998796e1fb6cfa33cd117337bbc` | `8b8d75e87ab0d66554054e2ea2be5153` | 26113 |
| 30000 | 30000000000 | 3417161876 | `54d655f7011cc45f7f2a2bcbda464dee` | `8b8d75e87ab0d66554054e2ea2be5153` | 24820 |
| 45000 | 45000000000 | 5174009527 | `b46b2ded0879ca3c6b7d7ce69a562565` | `8b8d75e87ab0d66554054e2ea2be5153` | 17590 |
| 60000 | 60000000000 | 6964917316 | `9b1b4b1dca0da8bace19545bd1c657d7` | `8b8d75e87ab0d66554054e2ea2be5153` | 16271 |

The named answers, `shell_idle` and `video.name`, are the same at every
stop on both builds, so only the pictures, instruction counts and audio
peaks tell the two apart.
