# Demolition Racer (1999)

## Release and setup

The European CD (En, Fr, De, Es, It), installed with its own setup
(Typical, No to DirectX 7.0a) on the built-in Windows 98 SE. The game's
version is unknown. At the time the setup couldn't install the Windows
Media Audio runtime (#2148), so its files were copied into
`WINDOWS\SYSTEM` by hand and its ACM key imported into `REGISTRY.REG`.
The game's 3D settings were set to 800x600 with fog, and one player
profile was made. `files.json` has the XXH3-128 of `DR.exe`, its
`binkw32.dll`, the runtime's `wmaudsdk.dll` and `msaud32.acm`, the
install's `REGISTRY.REG` and the disc.

- `--arg game=DIR` is that C: drive's folder, with `Program
  Files\Infogrames\Demolition Racer`, `WINDOWS` and `REGISTRY.REG`. It
  is C: in the machine, with an overlay.
- `--arg disc=FILE` is the CUE sheet of the CD, which is D:.

## Scene: race-a68d9c59

    python fixtures/run.py fixtures/demolition-racer/race-a68d9c59.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `DR.EXE` from power-on. Enter at the properties
  dialog at 20 s, Escape at 40, 60 and 66 s through the three films,
  then Enter at 75, 80, 85, 90, 97, 102 and 108 s through Single Race,
  the name, Select Game, Select Circuit and Select Car to the race,
  which is on screen from 135 s. The last stop is at 150 s. The name
  ends in the commit the plan was made on, the first main whose menus
  needed the Enter at 108 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3 drawn
  in software (checked at every stop), `pentium_ii`, 128 MB. 60000
  cycles, from 1999-11-01 12:00:00.
- **What it reaches:** the Bink films, the menus at 640x480 and the race
  at 800x600 on the Voodoo3, with rain. `video.voodoo.triangles` counts
  372,336 triangles by 120 s and 4,164,632 by 150 s.
- **Limits:** the input is at fixed times, with no waits. No key is held
  in the race, so the car stands at the start.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000016 | 10104349 | none | `59e77b2d364396559500942d21d91e39` | 0 |
| 40000 | 40000000000 | 1189044596 | none | `625b2ca2d02af7c8ab7cf1960d3d678e` | 24623 |
| 60000 | 60000000000 | 2370256450 | none | `df86214d4cf5cb09ce34b1dd3aa0af9e` | 20970 |
| 66000 | 66000000000 | 2727643993 | none | `76bfc9e875154cca1b5c28d08da1170b` | 9509 |
| 75000 | 75000000000 | 3263668964 | none | `1fffb42ea196a2bfe1ea3b4e3910d55a` | 0 |
| 80000 | 80000000016 | 3388023748 | none | `b4b56ef6b41fc131a5de43e05a7dc58c` | 12838 |
| 85000 | 85000000016 | 3539703713 | none | `c7f8af9024a00146ae1081959e2d5b84` | 14740 |
| 90000 | 90000000016 | 3696463628 | none | `8d674394ad240de28f122537804777dd` | 14323 |
| 97000 | 97000000016 | 3899192108 | `539837b2fd0b128220fd43f719799724` | `f939d0419384d1ddbae25f24cbe2f83c` | 15459 |
| 102000 | 102000000016 | 4079248399 | none | `42e75314e3e59640a6b5349629c002d7` | 16275 |
| 103000 | 103000000000 | 4103863464 | `4fb791e12678958fc73ba13bf2954035` | `783f4ed94c616af24aa1dca1e20e945a` | 15073 |
| 108000 | 108000000000 | 4211941323 | none | `b2a2b165de7d613cfe4d925a9ba71469` | 15633 |
| 109000 | 109000000016 | 4232550441 | `d9a855e88ab143756602e91446d35132` | `908e130897d683f8569abdf4ca3ffce1` | 15640 |
| 120000 | 120000000000 | 4871168741 | `9b6e33b42f2db8b3e96f36f893499ba5` | `c8364f58e7b0814435adb6995b05e179` | 15214 |
| 135000 | 135000000016 | 5713038343 | `fa12c26d07c8845136f144d39b94ac96` | `4b0c77eecc2375d5c904cabbfacf26b9` | 32768 |
| 150000 | 150000000016 | 6332699042 | `189231f859cb1cc8e000e91751f1f389` | `f09bb057c26513f5b184b97d72a13244` | 27082 |
