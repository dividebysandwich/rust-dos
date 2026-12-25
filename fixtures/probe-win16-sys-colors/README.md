# SetSysColors, 16-bit and 32-bit

What SetSysColors changes. Iron Helix (1993) gives the system's colors
values of its own for its palette.

`syscolor.c`, a 16-bit program, sets some colors, reads them with
GetSysColor and counts the WM_SYSCOLORCHANGE its window gets. The logs are
from Windows 98 SE (`results-win98se.txt`) and Windows for Workgroups 3.11
(`results-wfw311.txt`). `sys32.c`, a 32-bit one, starts the 16-bit
`sysset.c`, which sets two colors and ends, and then calls SetSysColors
itself. Last it starts the 16-bit `sysget.c`, which reads the colors after
`sys32.c` has ended (`sys32-win98se.txt`). All are from 86Box, on a desktop
of 256 colors:

- The colors named by the indices change, with their brushes
  (GetSysColorBrush), and the program's window is painted again. An index
  past the last color, or of -1, is ignored.
- The colors are the whole system's. The 32-bit program sees those the
  16-bit one set, and still does after that one has ended without putting
  them back. So does the 16-bit program with those the 32-bit one set.
- The calling program's top-level window gets WM_SYSCOLORCHANGE once a
  call, before SetSysColors returns, even if nothing changes or the count is
  0. A child window doesn't. The 32-bit window got the 16-bit program's one
  only with its own next SetSysColors, after reading messages for 4 s: that
  call brought two, and one in a run without `sysset.exe`
  (`sys32-alone-win98se.txt`). In rust-dos it comes when the window's
  thread next looks for messages, as another program's always do there.
- It returns 1. The 16-bit function does too, though it is declared to give
  nothing.
- On Windows 98 SE a palette's COLORREF becomes a color of the default
  palette: PALETTEINDEX(3) its fourth, PALETTEINDEX(200), past its end, the
  first, which is black, and PALETTERGB the nearest. Windows for Workgroups
  3.11 keeps the COLORREF as it is.

The built-in Windows does what Windows 98 SE does, for 16-bit programs too,
though Windows for Workgroups has only the colors 0 to 20. These differ
(#5105): it lacks Windows 98 SE's colors 25 to 28 and the 16-bit
GetSysColorBrush, and it keeps every color as it was given. At 256 colors
Windows makes some of them the nearest color the system palette keeps: the
window's in `sys32-win98se.txt`, and ten of them in "all 70,80,90" on Windows
for Workgroups. On Windows 98 SE, PALETTERGB(70, 80, 90) is also found
exactly once the system colors have been changed, and the colors 1, 10, 11,
12 and 24 keep the COLORREF, where the built-in Windows gives the nearest of
the standard ones, 808080.

The tests `set_sys_colors_changes_the_colors_it_names`
(`tests/win16/win16_user_tests.rs`) and
`set_sys_colors_changes_the_brushes_too` (`src/win32/user32/sysparams.rs`)
check the colors.

## Running it

`build.sh` needs OpenWatcom, and MinGW-w64 for `sys32.exe` (its compiler in
`MINGW`, else `i686-w64-mingw32-gcc`). The programs run as the ones of
`fixtures/probe-win16-gdi-bitmap` do. `syscolor.exe` writes
`C:\SYSCOLOR.TXT`, and `sys32.exe`, which needs `sysset.exe` and
`sysget.exe` in `C:\`, writes `C:\SYS32.TXT`. Both end with `done`.
