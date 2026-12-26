# MCIAVI's "put ... window at" with a size of 0, on Windows 98 SE

This probe was for Close Combat (Microsoft, 1996), whose films showed
nothing on the built-in Windows. The game opens each film with
`open D:\Data\Videos\intro.avi type avivideo alias vfwblows parent N
style child wait`, then sends `put vfwblows window at 237 158 0 0 wait`
and plays it. The built-in MCIAVI moved its window to 0 by 0 pixels.

`mciput.c` makes a window of its own and opens `C:\MCIPUT\T.AVI`, 32 by
24 pixels, as a child of it, as the game does. Then it sends puts with a
width, a height or both of 0, plays once, and sends a put with both set.
After the open and after each put, it logs:

- the window's place in the parent's client area, its size, and whether
  it is visible (GetWindowRect, MapWindowPoints, IsWindowVisible);
- the answers to `where v window` and `where v destination`.

It logs to `C:\MCIPUT\MCIPUT.TXT`. `make_avi.py` writes `T.AVI`, two
uncompressed frames. `build.cmd` builds `MCIPUT.EXE` with Visual Studio
2022's compiler (14.44) for x86, without the C runtime.

## The runs

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed disk image, with the program started from the `run=` line of
`WIN.INI`, by `tools/guest_probe.py`. Its log is
`results-win98se-86box.txt`. Main's (d07109b7a) is
`results-rust-dos-main.txt`, and the branch's is
`results-rust-dos-branch.txt`, which matches Windows 98 SE's apart from
the window handles. All three have CRLF turned into LF.

- A put with a width or height of 0 moves the window and keeps its
  current width or height: `at 237 158 0 0` keeps 32x24, `at 20 30 0 50`
  makes it 32x50, and `at 40 50 60 0` makes it 60x50. Main sizes the
  window 0 wide or 0 high.
- The window is hidden after the open, and visible after the first put,
  before any play. Main shows it only when a play starts.
- `where v window` gives the window's rectangle on the screen, as left,
  top, width and height: `4 23 32 24` for the child at the parent's
  client origin, which is at (4, 23) on the screen. Main gives its place
  in the parent, `0 0 32 24`.
- `where v destination` follows the window's client area in both.

## "client", and a put without a rectangle

Mayday: Conflict Earth (1998) puts the films of its intro with
`put avi1 window client at 159 103 320 240`, which main refuses with
error 259. `mcicli.c` sends puts with `window client`, with and without
`at`, to a child without a border, to one with a caption and to the
device's own overlapped window, and logs to `C:\MCIPUT\MCICLI.TXT`. It
ran as above, on a disk image with DirectX 7. The log is
`results-client-win98se-86box.txt`.

- `put v window client at X Y W H` places the window so that its client
  area is at X, Y and W by H: the window goes out by what AdjustWindowRect
  adds for its style. A width or height of 0 keeps the window's own.
- `put v window`, with `client` or not, gives the client area the
  picture's size and leaves the window where it is.
- `client` without `window` is error 273, and with `destination` 284.
  `where v window client` is 259.
- In MCI_PUT's flags, `client` is 400000h.
