# Star Wars Pit Droids

The scene uses the English Windows CD, version 1.0, with a Typical
installation and the bundled QuickTime 4.0.2 Full installation. Install
both under built-in Windows 98 SE on a private C: drive with the disc
mounted read-only as D:. From `D:\LUCASLEA\PITDROID`, run `SETUP.EXE`,
accept the default destination, and let it install QuickTime. Keep the
QuickTime settings at their defaults, skip its sample movie and ReadMe,
and leave the DirectX reinstall unchecked. Keep the whole C: folder
from setup, including the registry and `WINDOWS\SYSTEM`. The plan
requires an install without `Pit Droids Options.dat` so the game
chooses its first-run movie quality.

Run from the repository root with the installed drive and original ISO:

```text
python fixtures/run.py fixtures/pit-droids/intro.plan.json --setup voodoo3 --exe RUST_DOS --work OUTPUT_DIRECTORY --name intro --arg installed=INSTALLED_C_FOLDER --arg disc=DISC_ISO
```

The plan uses built-in Windows 98 SE, a Pentium II with 64 MB, the
Voodoo3 in software, 120000 cycles, and a start time of
`1999-08-20 12:00:00`. It starts the installed game from the DOS prompt
and samples the logo, crawl, and opening film. This checks QuickTime
playback through DirectDraw.

At each stop the run checks `video.voodoo.opengl=false` and saves
`activity.presents` and the display mode (`video.name`) from
`/api/status`, and `win32_calls.calls` from `/api/stats`. It types the
launch commands at 1 s and then stops at fixed emulated times. A change
to guest timing can shift the film relative to those stops. The surface
lock and unlock counts come from the emulator log.

On `00cebe3105511fbcb7792756a5cf697e7a5b1c82`, QuickTime's
`QUICKTIME.QTS` called `DDRAW.Surface_Lock` and `DDRAW.Surface_Unlock`
617 times each by 95 s, counting the collapsed lines for its call sites
in the log. The clip at 78 s shows the transport ship above Tatooine;
the clip at 95 s shows a pit droid at the arena. The audio peak is the
loudest sample since the previous stop.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000008 | 1242 | `14edf670b4890bfce195b9572874bf93` | `4e103409121e052fa6115b41ced3da65` | 0 |
| 15000 | 15000000000 | 1453393748 | `1134d7df2bb52b75e4fb171145583217` | `45cd248bfd1f6d4a9d70a45da147a0f2` | 24265 |
| 33000 | 33000000000 | 3477726910 | `d92ba82569a2760a3694c3c8c990e79f` | `ad04646d3bc1a2be2d209311114a9b8b` | 24598 |
| 58000 | 58000000000 | 6211959294 | `54fcfe5105eaf681893e75e77b72beb8` | `d9d3c9f3c648352be9d5bffdba18a704` | 24315 |
| 78000 | 78000000000 | 8515352313 | `7a36583689e922d90f26e9a1ca9786a7` | `720bb46b5ae68e9faea1b5263abeef19` | 29000 |
| 95000 | 95000000000 | 10536639642 | `58b3cf21891512f9dcf53736f1cc6454` | `7988e065e08034f944fe1a964d827226` | 26306 |
