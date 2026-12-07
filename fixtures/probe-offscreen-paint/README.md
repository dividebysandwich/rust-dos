# Offscreen popup painting probe

Run PAINTPRB.EXE in Windows 98 SE. The program writes C:\PAINTPRB.TXT
and shows the same results in a message box. Each trial posts a
private message before calling UpdateWindow without pumping the
queue. The fully offscreen windows have no update to paint, even
after an explicit InvalidateRect. The partly visible window reports
only the portion on screen. Visible updates paint synchronously
before a posted message is dispatched.

Build with a 32-bit MinGW compiler:

```sh
i686-w64-mingw32-gcc -march=i386 -mno-sse -fno-builtin -Os -nostdlib \
    -Wl,--entry,_entry paintprb.c -luser32 -lkernel32 -o PAINTPRB.EXE
```

## New damage versus stored damage

Build the second probe with the command above, replacing paintprb.c
with sequence.c, and run it in Windows 98 SE. Its three message boxes
report the cases in results-sequence-win98se.txt. It uses no files
from the game. "p" and "nc" count paint and nonclient paint messages
since window creation or, on a row named for painting, since the
UpdateWindow call reset them.

Windows ignores damage newly requested wholly outside the desktop,
including invalidation of the clipped part of a partly visible
window. A move without redraw doesn't recreate a discarded update.
A normal move into view creates a fresh update. Old damage remains
pending when a no-redraw move or shrink takes it offscreen.
GetUpdateRect then returns TRUE with an empty rectangle. UpdateWindow
still sends WM_PAINT and the probe validates the damage, so the move
or growth back into view without redraw has nothing left to paint.
