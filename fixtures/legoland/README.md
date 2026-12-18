# LEGOLAND startup

Use the English LEGOLAND CD, version V.0.229 (PE file version 0.2.2.9).
Install it on a release build of main f5b1121ec, started with
`--config` and a copy of `voodoo3.conf` that adds an empty folder as C:
and the CD's ISO as D: (`cdrom`), and has `D:\SETUP.EXE` in place of
its `[autoexec]`. In setup, choose Typical and the default destination,
and decline the README. Quit setup before running the plan. The `game`
argument is the installed C: folder and `disc` is the same ISO.

`files.json` has the hash of the `REGISTRY.REG` that this install
wrote. That file holds the built-in Windows' own keys too, such as the
display card's name and the desktop's size, so an install on another
build or with other settings can give another hash, and the runner then
refuses the run.

The plan starts from power-on in built-in Windows 98 SE with Voodoo3,
Pentium II, 128 MB and 100000 cycles. It shows the opening logos,
the narrated introduction and Player Details. It exercises two
DirectMusic directory scans and the loads of style and segment data
that follow. The base without the fix exits to DOS before the second
stop. The stops are at fixed emulated times, with no waits, so a build
that changes how long the introduction takes moves what each stop
shows.

| Stop | Expected picture hash | Mixer peak |
| --- | --- | --- |
| 10000 ms, opening logo | `314d946001c9c3eba309384303634e03` | 17920 |
| 65000 ms, narrated introduction | `ab24b5e52a600fb39f3cd899ee5d5e20` | 32768 |
| 160000 ms, Player Details | `07dd58a7b83ef88a1b48c17edd639e04` | 32768 |

The release build of 02d725cf32b7261e968cca82bc2cdf3cefcfc06b gave
these results, and its trace has two ScanDirectory, 213 EnumObject and
242 GetObject calls through 160 s. The release build of main
f5b1121ec3b3384b447893e655020a830c75fa39 gives the same pictures and
peaks.
