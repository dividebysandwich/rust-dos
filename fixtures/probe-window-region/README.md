# Children of a window with a region (Windows 98 SE)

`childrgn.c` gives a 100x100 window at 100, 100 a region of 20, 30 to 70,
80 with `SetWindowRgn`. A green child covers 10 to 90 of it, and a blue
child of that one covers 40 to 50 of its rows. It logs what the screen
shows, and which window `WindowFromPoint` finds, every ten pixels along
row and column 55, and the clip boxes of the windows' DCs. In the results,
`r`, `g`, `b` and `y` are the window's red, the child's green, the inner
child's blue and the yellow drawn on them, `T`, `C` and `I` the windows hit,
and `.-` another window.

What `results-win98se-86box.txt` shows:

- The children draw only within the region of the window they are in, and
  the clip boxes of their DCs end there.
- `WindowFromPoint` finds neither the window nor its children where the
  region doesn't reach.
- With its last argument TRUE, `SetWindowRgn` has what it uncovers painted:
  the parent where a child's region cut the child off, and the windows'
  own parts where a region was taken away.
- A child whose class has `CS_PARENTDC` draws with the parent's DC, within
  the parent's region alone.

`rgnmove.c` calls `SetWindowRgn` on one of two windows with the cursor
kept still, and logs the mouse messages of both. In
`results-rgnmove-win98se-86box.txt` every call, with a redraw or without,
gives the window that is then under the cursor WM_NCHITTEST, WM_SETCURSOR
and WM_MOUSEMOVE, also when it was under it before.

The programs are built with OpenWatcom:

```sh
wcl386 -bt=nt -l=nt_win -fe=childrgn.exe childrgn.c
wcl386 -bt=nt -l=nt_win -fe=rgnmove.exe rgnmove.c
```

The results are from Windows 98 SE in 86Box with a Voodoo3, run as
`docs/guest-probes.md` describes:

```sh
rust-dos-lock shared --name guest-probe-childrgn -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put CHILDRGN.EXE='C:\CHILDRGN.EXE' --run 'C:\CHILDRGN.EXE' \
    --log 'C:\CHILDRGN.LOG' --done done \
    --out fixtures/probe-window-region/results-win98se-86box.txt
```
