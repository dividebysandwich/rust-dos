# The help viewer of a caller that always paints

Hard Truck: Road to Victory's main menu invalidates its window in a loop, so
a WM_PAINT always waits in its queue. Does the help that it opens show
meanwhile? `helpbusy.c` calls WinHelp and then takes messages for 15
seconds, first at rest and then invalidating its window before each look at
the queue. It logs when the viewer's window is there and shows, which
messages its loop took, and which windows of other programs show. Build it
with OpenWatcom:

    wcl386 -bt=nt -l=nt_win helpbusy.c user32.lib gdi32.lib

It opens `C:\ANY.HLP`, for which any help file of WinHelp's does (not one of
Windows 98's own, whose .HLP files open HTML Help). The run used a game's,
which isn't here. `results-win98se-86box.txt` is Windows 98 SE's log, from
86Box.

- The viewer's frame, MS_WINHELP, is there as WinHelp returns, in another
  process.
- With this file the viewer first shows a dialog of its own over the hidden
  frame. The dialog shows and is in front, whether the caller rests or always
  paints. The frame shows once HELP_QUIT has closed the dialog.
- The caller that always paints gets no WM_TIMER: 18 a second at rest, none
  in 15 seconds then.
- The caller's loop takes no message for a window that isn't its own.

rust-dos's viewer runs on the caller's thread. Its windows' paints and
timers come before the caller's paints, so they don't wait for the caller
either. But they do come out of the caller's PeekMessage, and a loop that
doesn't dispatch them gets nothing else as long as the viewer has something
to paint. No 16-bit caller was tried.
