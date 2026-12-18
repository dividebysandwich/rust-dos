# WinQuake (Quake, 1996)

`WINQUAKE.EXE` of GOG's Quake, on the built-in Windows 98 SE. Its
version is unknown; the files the scene depends on are in `files.json`.
WinQuake draws through SciTech's WinDirect (`WDIR32.DLL`, `WDIR16.DLL`)
and PM/Pro (`PMPRO32.DLL`, `PMPRO16.DLL`), whose 32-bit halves call their
16-bit halves through `QT_Thunk`.

## Setup

- `game`: the installed game's folder, with `Winquake.exe`,
  `PMPRO16.DLL` and the others at its top and `Id1` beside them.
  Mounted as C: with an overlay.
- `disc`: the game's CUE sheet (`game.cue`), which names its image
  (`game.gog`). Mounted as D:.

## start: from power-on to the first blocker

`start.plan.json` with `s3.conf` (S3 Trio, Pentium II, 64 MB, the
built-in Windows 98 SE at 16 bits). The autoexec starts `WINQUAKE.EXE`
from C:\ with no arguments. No input; a shot every few seconds from 5 to
90 s. WinQuake ends within the first 5 s on both builds below, so every
shot is the DOS prompt it goes back to: the log is what shows how far it
got.

    python fixtures/run.py fixtures/winquake/start.plan.json --setup s3
      --exe EXE --work DIR --name NAME --arg game=GAME --arg disc=CUE

Results (`compare.py --table`):

| Build | Instructions at 5 s | Picture | What the log shows |
|---|---|---|---|
| main 66b77eb1a | 185,334,653 | `648221fd8fee1f02ae81cf16f81b7339` | `#GP(0584) at 0137:02CB07BF` in PMPRO32.DLL, then WINQUAKE.EXE's unhandled exception there (#3410) |
| #3432 1d2dc1334 | 186,207,623 | `648221fd8fee1f02ae81cf16f81b7339` | past that #GP; `WDIR16`'s `GDI.Death`, then `#GP(0000) at 0517:0F6A` in WDIR16's call of the VDD's API (#3436) |

Both builds take the same stops' times; the instruction counts then go
up by the same amounts to 90 s.
