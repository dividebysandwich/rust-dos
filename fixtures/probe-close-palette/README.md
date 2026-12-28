# Which palette is in front once a window is destroyed

`closepal.c` is a 16-bit program for a desktop of 256 colours, on Windows
3.1 or later. A window that covers the screen, the game's, realizes a
palette of 256 `PC_RESERVED` entries in the background, and a small second
window, the film's, realizes another in front. Then the second window is
destroyed, or its palette deleted, or both, and the first window realizes
its palette in the background again and animates it. These are the calls of
Hell Cab (1993) and its film player, in their order; the other cases leave
one of them out or change it: among them the film's window owned by the
game's, minimized in place of destroyed, and a game that realizes its
palette in front when WM_QUERYNEWPALETTE asks it to. Each case runs in an
instance of its own, and the first one once more later.

`sh build.sh` builds `CLOSEPAL.EXE` with Open Watcom, whose folder is in
`WATCOM`. The program writes `C:\CLOSEPAL.LOG`, and `done` as its last
line. Each `game`, `film` and `after` line gives the system palette as runs
of entries: G for the game's colours, F for the film's, N for those the game
animates to, with the number of the first one, and "other" for the rest. The
messages are WM_QUERYNEWPALETTE (30F), WM_PALETTEISCHANGING (310) and
WM_PALETTECHANGED (311), with the window that got it.

| Log | System |
|---|---|
| `results-wfw311-86box.txt` | Windows for Workgroups 3.11 in 86Box, a 486DX2-66 with an S3 Trio64 and S3's driver, 640x480, 256 colours |
| `results-win98se-86box.txt` | Windows 98 SE in 86Box, the standard machine of `tools/guest_probe.py`; the program found a desktop of 256 colours |
| `results-rust-dos-win31-shims.txt` | rust-dos at dedf23465, `windows_shims=win31` and `windows_color_depth=8` |

## What it shows

- When the film's window, an unowned popup, is destroyed, Windows 3.11 sends
  both windows WM_PALETTECHANGED with the film's window as wParam, then
  WM_QUERYNEWPALETTE to the game's, and the game's palette gets its entries:
  "game again" is all G, with SYSPAL_STATIC and SYSPAL_NOSTATIC, whether or
  not the film's palette was deleted.
- Windows 98 SE sends only WM_QUERYNEWPALETTE in those cases and leaves the
  film's colours on the screen, also when the film's palette was deleted
  before: the entries that the film took stay F in "game again". The game's
  window, active after the film's, has a palette, so USER doesn't realize
  the default one (`src/win32/user32/palette.rs`). After a film palette of
  100 colours the other entries are neither's there. With SYSPAL_STATIC the
  game had no entries before the film either.
- With the film's window still open, both leave the film's colours, whether
  or not its palette was deleted.
- With the film's window owned by the game's, or minimized, Windows 3.11
  does what Windows 98 SE does.
- Once the game realizes its palette in front, also when WM_QUERYNEWPALETTE
  asks it to, it gets its entries on both.

Not covered: a next window without a palette, a destroyed window that isn't
the active one, a program in front of the one that destroys, and the end of
a task.

rust-dos with the shims gives Windows 3.11's log in all 19 cases, but for
three things. RASTERCAPS (`caps`) is Windows 98's. When the game realizes in
front on WM_QUERYNEWPALETTE, its own window gets WM_PALETTECHANGED before
the film's, on both real systems after it. And in the seven cases in which
the game's palette gets no or few entries, its brushes draw another colour
(`drawn`), as they do without the shim.

rust-dos has Windows 98 SE's behaviour, and Windows 3.1's for a 16-bit
program with the shim `Win31PaletteAtDestroy`
([docs/compatibility-shims.md](../../docs/compatibility-shims.md)).
