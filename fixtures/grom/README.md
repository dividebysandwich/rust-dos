# Grom (2002)

The CD release on two discs, installed on the built-in Windows 98 SE.
Its version is unknown; the files the scene depends on are in
`files.json`. `LAUNCH.EXE` is protected by SafeDisc, whose DLL joins the
16-bit `SIntf16.dll` (written to `C:\WINDOWS\SYSTEM` as it starts) with
flat thunks.

## Setup

- `game`: the installed C: drive's folder, with `Program Files\Grom`
  and `WINDOWS` at its top. Mounted as C: with an overlay.
- `disc`: the second disc's CUE sheet (`grom2.cue`), which names its
  image (`grom2.bin`). Mounted as D:. With the first disc, the game asks
  for the second.

## launch: from power-on

`launch.plan.json` with `voodoo3.conf` (Voodoo3, Pentium II, 128 MB, the
built-in Windows 98 SE). The autoexec starts `RUN\BIN\LAUNCH.EXE`. No
input; a shot every 15 s to 120 s.

The SafeDisc DLL's `ThunkConnect32` loads `SIntf16.dll`, whose entry
calls `KERNEL.AllocSelector` and `KERNEL.FreeSelector`, and the two
blocks join. `GROM.EXE` then ends with exit code 6 at about 30 s, with
no window or message, and the shots from 30 s on are the DOS prompt.
That happens on main 66b77eb1a too; why isn't known.

    python fixtures/run.py fixtures/grom/launch.plan.json --setup voodoo3
      --exe EXE --work DIR --name NAME --arg game=C_FOLDER --arg disc=CUE

Results of main 66b77eb1a and #3432 1d2dc1334, the same at every stop
(`compare.py --table`):

| Stop (ms) | Instructions | Picture |
|---|---|---|
| 15000 | 92,903,842 | `39350e04813015423835ddb06c95fd1e` |
| 30000 | 101,142,247 | `59257fde0a67f396723a99aa14f8bcf8` |
| 120000 | 101,253,553 | `59257fde0a67f396723a99aa14f8bcf8` |
