# Which palette is in front once a window is destroyed

`closepal.c` is a 16-bit program for a desktop of 256 colours, on Windows
3.1 or later. A window that covers the screen, the game's, realizes a
palette of 256 `PC_RESERVED` entries in the background, and a small second
window, the film's, realizes another in front. Then the second window is
destroyed, or its palette deleted, or both, and the first window realizes
its palette in the background again and animates it. These are the calls of
Hell Cab (1993) and its film player, in their order; the other cases leave
one of them out or change it. Each case runs in an instance of its own.

`sh build.sh` builds `CLOSEPAL.EXE` with Open Watcom, whose folder is in
`WATCOM`. The program writes `C:\CLOSEPAL.LOG`, and `done` as its last
line. Each `game`, `film` and `after` line gives the system palette as runs
of entries: G for the game's colours, F for the film's, N for those the game
animates to, with the number of the first one, and "other" for the rest.

| Log | System |
|---|---|
| `results-wfw311-86box.txt` | Windows for Workgroups 3.11 in 86Box, a 486DX2-66 with an S3 Trio64 and S3's driver, 640x480, 256 colours |
| `results-win98se-86box.txt` | Windows 98 SE in 86Box, the standard machine of `tools/guest_probe.py`; the program found a desktop of 256 colours |

## What it shows

- Once the film's window is destroyed, Windows 3.11 gives the game's
  palette its entries: "game again" is all G, with SYSPAL_STATIC and
  SYSPAL_NOSTATIC, whether or not the film's palette was deleted. Every
  top-level window gets WM_PALETTECHANGED (311h) before.
- Windows 98 SE leaves the film's colours on the screen in each of those
  cases, and the game's palette gets no entry: "game again" is all F, also
  when the film's palette was deleted before. The game's window, active
  after the film's, has a palette, so USER doesn't realize the default one
  (`src/win32/user32/palette.rs`).
- With the film's window still open, both leave the film's colours, whether
  or not its palette was deleted.
- Once the game realizes its palette in front instead, it gets its entries on
  both.

rust-dos has Windows 98 SE's behaviour, and Windows 3.1's for a 16-bit
program with the shim `Win31PaletteAtDestroy`
([docs/compatibility-shims.md](../../docs/compatibility-shims.md)).
