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
Pentium II, 128 MB and 100000 cycles. It shows the opening logo at 10
seconds, then waits for the Player Details screen that follows the
narrated introduction, a picture that stays until the player clicks
(`wait_frame`), and stops when it comes. On the way it exercises two
DirectMusic directory scans and the loads of style and segment data
that follow. The base without the fix exits to DOS during the
introduction, and the wait then fails.

| Stop | Expected picture hash | Mixer peak |
| --- | --- | --- |
| 10000 ms, opening logo | `314d946001c9c3eba309384303634e03` | 17920 |
| Player Details, met at 132645 ms | `07dd58a7b83ef88a1b48c17edd639e04` | 32768 |

The release builds of main 774accb3b and 3775c6144 give these results
and meet the wait at the same time. Their traces have two
`DMLOADER.Loader_ScanDirectory`, 213 `Loader_EnumObject` and 242
`Loader_GetObject` calls by then, counting the collapsed "xN more"
lines.
