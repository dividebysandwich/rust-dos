# Quake II

## Release and setup

Quake II 3.20, GOG's "Quake II (Original)", without GOG's launcher,
music wrapper (`winmm.dll` and its Ogg libraries) or other GOG files:
the game's own files as the 3.20 release ran them. `files.json` gives
the XXH3-128 of `quake2.exe`, `ref_gl.dll`, `baseq2/gamex86.dll` and the
three `baseq2` paks, which hold the demo.

- `--arg game=DIR` is the folder with `quake2.exe`: C: in the machine,
  with an overlay. No CD is in the machine: `cd_nocd 1` turns the music
  off.

## Scene: demo1

    python fixtures/run.py \
        fixtures/quake-ii/demo1.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `QUAKE2.EXE +set vid_ref gl +set cd_nocd 1 +map
  demo1.dm2` from power-on: the game's first demo, a run through base1
  with soldiers fighting, through ref_gl at 640x480. No input. Stops
  every 2.5 s from 20 to 90 s, all with pictures; the demo ends at about
  77 s and the last picture stays from there.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, `svga_voodoo3`
  (checked at every stop by `video.adapter`), `pentium_ii`, 128 MB.
  120000 cycles, from 1998-12-01 12:00:00.
- **What it reaches:** the built-in OPENGL32 on the Voodoo3: every
  triangle goes through the Direct3D HAL to the built-in Glide's
  `draw_triangle`, which hands it to the card whole, or as register
  writes while a swap waits. The setup has the card drawn in software.
  `video.voodoo.triangles` counts the triangles, `whole_triangles` those
  handed over whole, and `bus_writes`, `write_runs` and `run_writes` the
  register writes that came from the bus one at a time and in runs.

### Results

Build: perf/issue-2904-glide-triangle-runs at 8a1896c3e (XXH3-128 of the
program `2236e315eee5c591edce0dbabbe27a4d`). One run from power-on. Main
at 6ffd687a2 gives the same pictures, instructions and named answers at
every stop.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000008 | 1447899264 | `d1c6ecfaf1d678e7b1c71c9ab69bf8bd` | `f1596e9733a766f80d9179c9e238b237` |
| 22500 | 22500000008 | 1574221449 | `5f2a01c4aa83334f197eff082e43f1dd` | `ccf491c67200dae5d3b6dadc9f9ace70` |
| 25000 | 25000000008 | 1729121665 | `adf9b4905f1c00b27d4d93de6da35dff` | `dc5ca35d4cb52a0835de1874ebfaec13` |
| 27500 | 27500000000 | 1837852885 | `bbc66d60750d5a4cfc2abe1cfd9bcb86` | `cf4bbba108ab1885117b62b0dbba6595` |
| 30000 | 30000000000 | 2009325446 | `16c6f0dcb7ba23f5bb3cbda96acdb7f3` | `ef9310947e2479f0f6d60f9d09f419b3` |
| 32500 | 32500000000 | 2125642910 | `4ee92bf50f291ee1dc13216f954b4bb2` | `57b09057890cd4e2a36344d6837dc324` |
| 35000 | 35000000000 | 2235707459 | `bebd345bbd158b63ded349d6e40fadf8` | `6bb5c6d6285bb03dd1bf8f3829f0b1a7` |
| 37500 | 37500000008 | 2383682481 | `d11854ec760e405145a0482a99257c95` | `9b37d2e781cb600c33ec4387b2f358dc` |
| 40000 | 40000000008 | 2517544376 | `c86c36e38f72b77ea233d95129a2924f` | `5c00ae42b3c82e9c2877dd3d1bf0422c` |
| 42500 | 42500000008 | 2662183394 | `379b121f7af031f9d4f5556c20186daa` | `c41b76541591ea53cc888881fa9324a9` |
| 45000 | 45000000008 | 2767004109 | `8973a25e36d678915c84ec62ad4d5cdb` | `03a57dc618149e31793e08b9731ea46c` |
| 47500 | 47500000000 | 2828283851 | `5c7340b9af7cc556bfb90f3067358e65` | `c9aa258bc797132a6d11e167272e9716` |
| 50000 | 50000000000 | 2963264891 | `f6cfc05decf26c641cd1f3bb6fbb09f7` | `bf60d82e8bc85db37948dc5c7a93539f` |
| 52500 | 52500000000 | 3068046806 | `078218d457bc8e3fc301f34bf7d1a974` | `b63a494d57d12ea67d5188c3985bedae` |
| 55000 | 55000000000 | 3250209777 | `7533915c9783a0ae34b2ce2b6bf987bd` | `7315daa0c56cad5b29cdf632c92288ac` |
| 57500 | 57500000008 | 3430077535 | `e63e750bc57d31b228e1ea653d1503f1` | `bcdbd285aa67cef43bc31c5166ddca99` |
| 60000 | 60000000008 | 3526763281 | `932c9ef97ccd9de58cdb1b4731265511` | `ee0937a9c83e8771a0342120265efeb3` |
| 62500 | 62500000000 | 3634134004 | `ed125dac005f87c53a96902d7c1f70d7` | `b117103c5516f90de799ba1fcf1c3ea0` |
| 65000 | 65000000000 | 3765463696 | `6970d0c3d306e182aa0a7ad2a3fd49bc` | `e97d1ef364ebc27eecdd21595b3c84b7` |
| 67500 | 67500000000 | 3892910626 | `5fd6961f4b2caf90e7ffb69068d51882` | `7371c181b93f34c250b55ce5f1c71f2f` |
| 70000 | 70000000000 | 4155699187 | `9794bda03fc656ec515d42180fd2c9e3` | `f2e02be48e8192208945c914e5efeb32` |
| 72500 | 72500000008 | 4284920789 | `502c52613dfb2d2431a99606f79890d8` | `e67f31cd48445834c5fd8e6821271def` |
| 75000 | 75000000008 | 4376220713 | `ae3298404158ead2160fc0defdbba9c9` | `3fdccd0297f09b77492000a8d2e9bb6c` |
| 77500 | 77500000008 | 4419544190 | `24bda554af51a4c92a420b6c00834fbb` | `1d245bd32c8143a9145a80fafc668b55` |
| 80000 | 80000000008 | 4456163102 | `24bda554af51a4c92a420b6c00834fbb` | `1daa8ed50805bbc3231fb95bc7388998` |
| 82500 | 82500000008 | 4492782082 | `24bda554af51a4c92a420b6c00834fbb` | `895973f6499465c1b014a0a92db22cdc` |
| 85000 | 85000000008 | 4529401029 | `45a4a968e2b7c45cec7a89f7fd608a5c` | `d293c0f12b32d30593b77b7fd0dab242` |
| 87500 | 87500000000 | 4565873167 | `45a4a968e2b7c45cec7a89f7fd608a5c` | `be1311316f0e404c562b029d7a132adc` |
| 90000 | 90000000008 | 4602395260 | `45a4a968e2b7c45cec7a89f7fd608a5c` | `c8aba2a69370a8c5166adf571891a959` |
