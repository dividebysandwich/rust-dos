# ACM 1918

## Release and setup

The scene starts an installed copy of the game, and shows its intro and
menu. The version is unknown, and so are its patches and how the copy
was installed: no setup was run for this scene.

- `--arg installed=DIR` is the game's folder, with `ACM1918.exe`,
  `MOVIES` and `Drivers` in it. It is C: in the machine, with an overlay,
  so a run changes nothing in it.

`files.json` checks only the files below. Another install can have the
same ones and differ elsewhere.

- `ACM1918.exe` is the program that the scene starts.
- `MOVIES/intro.avi` is the film whose sound the scene is for. The trace
  has no file names. The sound stream in the trace is 799665 samples
  long, as it is in this file's header.
- The six DLLs in `Drivers` are the only files there. Before its dialog,
  the game finds six files and calls `LoadLibraryA` after each one. The
  trace doesn't name them, so that these are the six is worked out from
  the count and from the drivers that the dialog lists. They can change
  how the game draws or plays.

The scene uses `voodoo3.conf`: the built-in Windows 98 SE, a Voodoo3
drawn in software (checked at every stop), `pentium_ii`, 128 MB and
`windows_call_log=all`. 200000 cycles, from 1999-12-01 12:00:00. There is no
CD drive. The game tries twice to open an MCI device (`mciSendCommandA`
with 0803h, MCI_OPEN), and both calls give 010Ah
(`MCIERR_CANNOT_LOAD_DRIVER`), so this scene has no CD audio. It asks
for no key or CD up to its last stop.

The trace shows no saved choice of driver. Up to the dialog's selection
of its first line, the game has opened no file with `CreateFileA` or
read a registry value, and it has used no call for `.ini` files. Later,
it calls `CreateFileA` 310 times, all for reading, and 2 of the calls
fail. The trace doesn't name these files, so one of them can hold other
settings. The game opens or creates a registry key with
`RegCreateKeyExA` before the list is filled, and again after Start Game
is pressed. The second time, it then sets one value of 4 bytes. The only
file in the overlay after a run is `REGISTRY.REG`.

## What the scene reaches

The game reads the film's sound with `AVIStreamRead`. It is 16-bit
stereo PCM at 44100 Hz, with blocks of 4 bytes and a `dwSampleSize` of
4. Its 19 chunks have no leftover bytes, and none is empty or smaller
than a block. So the scene can't show the reads that #2448 is about. Its
pictures and peaks show whether a program with such a stream still draws
the same at the stops, and has sound in the same stretches. Only the log
has the codes that its reads get. It has neither the bytes read nor the
counts returned.

**In the log:** 209 `AVIStreamRead` calls for the sound stream
(`007701F8` in these runs), all with a buffer of 16384 bytes. 195 read
4096 samples, one reads 945, and 13 then ask for 0 samples at 799665,
the end. None asks for `AVISTREAMREAD_CONVENIENT`. Look at the results
of the last 13, which `compare.py` doesn't compare:

- bed989ed gives 0 (`AVIERR_OK`).
- 6ee0a342, which has #2454, gives 80044073h (`AVIERR_NODATA`).
- 0954f501b, which has #3851, gives 8004406Dh (`AVIERR_FILEREAD`), as
  Windows 98 SE gives for a start with no data after it in
  `fixtures/probe-avi-read-convenient`.

The other 196 give 0 on these builds. What the game does with the 13
results isn't known: the stops are the same with 80044073h and with
8004406Dh.

## Scene: intro

    python fixtures/run.py fixtures/acm-1918/intro.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR

- **What it runs:** `ACM1918.EXE`, from `[autoexec]`. At 8 s the plan
  presses Start Game in the game's driver dialog, where "Primary Display
  Driver : Direct3D HAL" is selected. There is no other input.
- **What it shows:** the dialog at 8 s, a black screen at 10 s, the
  intro at 15, 20 and 25 s, and the menu from 30 s on.
- **Audio peaks:** each covers the time since the stop before, and the
  first one since the startup pause. They show that there was sound in
  each of the four stretches from 10 to 30 s, and none before 10 s or
  from 30 to 40 s. Equal peaks don't show that the sound is the same, or
  what played it.
- **Limits:** the log of a run is 35205663 bytes on both builds. The
  emulator keeps at most 64 MB of it, so a longer one is cut. A cut log
  doesn't count, because calls can be missing from it. A run writes about
  37 MB in its output folder. The click is at a fixed place and emulated
  time, so look at the pictures.

### Results

Builds: main at bed989ed, and 6ee0a342, which has #2454. Neither has
main at ea6f6be4, which the branch got later. One run of each, with the
runner at 3ec5bd49. `compare.py` says that they are identical, so there
is one table.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 8000 | 8000000005 | 1860286 | `cf87aae301dd7d5fd5b66a3635014f6f` | `d48ef3e9be5e68c647639374f28bef00` | 0 |
| 10000 | 10000000000 | 16864681 | `b51a10493295171c22c46cedc2200d9a` | `d48ef3e9be5e68c647639374f28bef00` | 0 |
| 15000 | 15000000005 | 437242796 | `218aaa558f1d571e77fcd91d9242614f` | `d48ef3e9be5e68c647639374f28bef00` | 16383 |
| 20000 | 20000000005 | 815510075 | `9a50801d9bc72ddc22272bbc0872360f` | `d48ef3e9be5e68c647639374f28bef00` | 16383 |
| 25000 | 25000000005 | 1193695618 | `f101bf8b5d8613f7a85c5d05d18a1801` | `d48ef3e9be5e68c647639374f28bef00` | 16383 |
| 30000 | 30000000005 | 1493954353 | `618aa86d6c8c51a262d649f4fd7ac47d` | `d48ef3e9be5e68c647639374f28bef00` | 16383 |
| 35000 | 35000000000 | 1524736854 | `ded0e1d6f213d873c2eee1e6e6ea6284` | `d48ef3e9be5e68c647639374f28bef00` | 0 |
| 40000 | 40000000005 | 1555509687 | `956f290cadfb7edf781b2277e78be61c` | `d48ef3e9be5e68c647639374f28bef00` | 0 |
