# Prince of Persia 3D startup

The scene uses the unmodified English retail game installed in built-in
Windows and the original US play disc (Disc 2). It runs
`POP3D.EXE` from the default installation folder without input.

```text
python fixtures/run.py fixtures/prince-of-persia-3d/startup.plan.json \
    --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
    --arg game=INSTALL_DRIVE --arg disc=PLAY_DISC_CUE
```

`game` is the C: drive with the installed game and registry. The runner
applies an overlay. `disc` is the read-only play disc on D:.

The setup uses built-in Windows 98 SE, Voodoo3 in software, Pentium II,
128 MB, and 100000 cycles. The scene reaches the VWIN32 code-1 IOCTL
calls at `004D84E1` used by Get Drive Map Info. The log shows four
successful calls, then `DirectInputCreateW`. The menu is visible at
the 100-second stop.

## Results on main

Build `9175bc7a2708f3a5388503ce1c2321537c9dbafe`. Build
`97a2b32118a2d86145d5a6f1f1066c0fab0a2cde` matches all three stops.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 15000 | 15000000000 | 1258150271 | `386302e624134580e003cc9c33340923` | `94d9662fc9f5896f255d7b9b9b62c706` |
| 35000 | 35000000000 | 3226958012 | `b51a10493295171c22c46cedc2200d9a` | `94d9662fc9f5896f255d7b9b9b62c706` |
| 100000 | 100000146590 | 7289323276 | `d35fd03594f828a0861839f77b6cf464` | `94d9662fc9f5896f255d7b9b9b62c706` |
