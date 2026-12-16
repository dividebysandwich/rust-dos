# Kawasaki Jet Ski Watercraft

Encore Software English retail CD, release 1.0, disc label ENCORE.
The BIN/CUE has one data track and nine audio tracks. The fixture takes
the CUE and its track file and a drive C folder from a clean install,
before the first game launch.

1. Mount the CD under built-in Windows 98 SE and start `LAUNCHER.EXE`.
2. Select Install, accept the license and the default destination, and
   finish the standard Wise installation. Keep the resulting registry
   alongside the installed files.
3. Give `fixtures/run.py` the installed drive C folder and the CUE.
   Its C: overlay keeps the installed folder intact.

```sh
python fixtures/run.py fixtures/kawasaki-jet-ski/d3d-race.plan.json \
  --setup voodoo3 --exe RUST_DOS --work RESULTS --name kawasaki \
  --arg installed=INSTALL --arg disc=DISC.cue
```

The plan starts from power-on under built-in Windows 98 SE, Voodoo3,
Pentium II, 128 MB and 60,000 fixed cycles. It opens the CD launcher,
accepts Direct3D, continues from the scrolling notice to Bermuda Depths,
and accelerates through the opening of the race. Deterministic mode
draws the Voodoo3 in software. It covers the startup mode query and
opening race. The final stop is during the opening lap.

In `c0a480b40b797dd6dcec3bd8985be846c580b4a1`, the game makes one
`IDirectDraw4::GetDisplayMode` query with a 108-byte description
(#4336, #4339). The Win32 log shows success, then
`IDirect3DDevice2_DrawPrimitive` and `Surface_Flip` calls. The
`activity.flips` counter adds 11 between 150 s and 156 s, reaching
822 from power-on. The merge build and the separately built reviewed
head of #4339 match at every stop.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 6000 | 6000000000 | 359901024 | `1353e98ad9947426454b34dabb1dc701` | `54cfcec428f64e2a71bfe6567e6ce747` | 0 |
| 9000 | 9000000016 | 366541420 | `1aa86a492465824a3b34e773fd2e2e37` | `e6cd9d53e2ef354a113d502736e32726` | 0 |
| 16000 | 16000000016 | 366754834 | `b51a10493295171c22c46cedc2200d9a` | `b23b1d0fd93c364764b5f20cde2b5e95` | 32767 |
| 100000 | 100000000000 | 4807235793 | `d296094aa8fbbd4ee5160cbb41882cc7` | `a8cab9de5a39c5ed9b2a90bfa6864ef2` | 32768 |
| 120000 | 120000000000 | 6005566747 | `479d53bbe656179e5333ce2b86714f56` | `b283da6b21b1966308de01d793acf388` | 19938 |
| 150000 | 150000000000 | 7786413214 | `2b73b099d8a205bc6e1e678aa4c73812` | `180ae03f333d09556db4a9a20aa28ae3` | 32768 |
| 156000 | 156000000000 | 8145037728 | `2655a6d4499244dbee64d063c88fe394` | `8822712dd9eba91c0c72bbaa2fbf100a` | 25949 |
