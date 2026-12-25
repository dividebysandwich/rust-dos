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

`rgnmove.c` calls `SetWindowRgn` with the cursor kept still and logs the
mouse messages. In `results-rgnmove-win98se-86box.txt` the second before
each call has none, and every call, with a redraw or without, gives the
window that is then under the cursor WM_NCHITTEST, WM_SETCURSOR and
WM_MOUSEMOVE once: also when it was under it before, and when the call is
for a hidden window or one elsewhere.

A child is found by its own region in the same way. While another window
has the capture, that window gets the WM_MOUSEMOVE. A window that answers
each WM_MOUSEMOVE with SetWindowRgn gets the next one at once: the probe
stops such a loop after a second, with thousands of moves handled and no
WM_PAINT.

`rgnpaint.c` logs what `SetWindowRgn` invalidates, before any message is
taken, and the messages in the call and after it, for windows with and
without a frame, clipping, `CS_SAVEBITS` and `CS_PARENTDC`.
`results-rgnpaint-win98se-86box.txt` shows:

- Children are to paint what newly shows of them, and nothing where the
  region hides them as before. Where a parent's region shrinks and grows,
  some children also get parts that the call has just hidden, which
  rust-dos leaves out.
- Where a child's region changed, its parent is to paint too, without
  WS_CLIPCHILDREN also where the child shows now, and the siblings there.
- A child that paints before its parent takes what it painted out of the
  parent's update region, less what its own region cuts off. The region of
  a window between them doesn't count.
- With WS_CLIPCHILDREN and WS_CLIPSIBLINGS, what other windows cover is
  left out, where rust-dos often invalidates it too (#5101).
- A transparent sibling above a child whose region changes is to paint
  there, and a region set on a child's child concerns those two alone. The
  same region set again invalidates nothing.
- `ChildWindowFromPoint` goes by a child's region, and gives no window
  where the parent's own region cuts it off.
- A minimized window with a region that misses its caption neither shows nor
  is hit, where one without a region does and is. rust-dos has no taskbar,
  so a minimized top-level window shows and takes clicks on all of its
  caption.
- With a redraw or without, the call sends WM_WINDOWPOSCHANGING,
  WM_NCCALCSIZE and WM_WINDOWPOSCHANGED, and with one it erases before it
  returns. rust-dos sends none of these three and erases with the next
  WM_PAINT.

`rgnbegin.c` has a window that gives itself a new region between BeginPaint
and EndPaint, as the arrow of LEGO Creator: Knights' Kingdom does, and logs
the messages, the DC's clip box and the picture. It also logs what is to
paint after a show and other changes. `results-rgnbegin-rust-dos.txt` is
rust-dos's log. `results-rgnbegin-win98se-86box.txt` shows:

- A show has all of the window painted, also outside its region, and its
  children, one that the region hides too. So has InvalidateRect. If the
  window's region lies off the screen, or for a child outside its parent,
  neither the window nor its children have anything to paint. A child that is
  shown by itself where its parent's region hides it has nothing either, also
  once it comes into view without a redraw. A window that goes away from
  over a popup has only what shows of the popup painted.
- A framed child whose region cuts its frame off still gets WM_NCPAINT as
  it is shown.
- BeginPaint's DC stays clipped to what was to paint when the window gets a
  new region, and to that region too. The arrow is whole there because all
  of its window was to paint after the show.
- So it does when the region changes in WM_ERASEBKGND. BeginPaint's rcPaint
  is still the box from before it.
- For a popup with a class or own DC, a new region with a redraw clips the
  DC to the new region alone. rust-dos keeps the clipping there.
- A CS_PARENTDC child's DC isn't clipped to its region.
- The parent's region, a move, another size, a window over a part of the
  window, a hide and show, and SWP_FRAMECHANGED don't end the clipping to
  the update region either.
- A DC from GetDCEx with DCX_INTERSECTRGN keeps the region it was given.
- rust-dos differs in what follows from the way it moves windows and lists
  what they cover. A move or a larger size of a window with a region leaves
  nothing to paint on Windows 98 SE. A child from over which another window goes is to paint
  there also outside its region, and one that is shown wholly under another
  window has nothing to paint. `rcPaint` is taken after WM_ERASEBKGND in
  rust-dos.
- In the game's case Windows 98 SE erases the child after its parent has
  painted, so the erased part of the old region stays on the screen.
  rust-dos erases it before, and the parent paints over it. A window without
  a frame gets no WM_NCPAINT here as it is shown (#3905, #3824) or gets a
  region with a redraw. As a popup hides, the window behind it gets
  WM_WINDOWPOSCHANGING, WM_NCPAINT and WM_ERASEBKGND on Windows 98 SE before
  the popup's WM_WINDOWPOSCHANGED, and in rust-dos only WM_ERASEBKGND, after
  it.
- GetDCEx with DCX_INTERSECTUPDATE didn't clip to the update region, which
  no program at hand uses and rust-dos doesn't look at.

The programs are built with OpenWatcom:

```sh
wcl386 -bt=nt -l=nt_win -fe=childrgn.exe childrgn.c
wcl386 -bt=nt -l=nt_win -fe=rgnmove.exe rgnmove.c
wcl386 -bt=nt -l=nt_win -fe=rgnpaint.exe rgnpaint.c
wcl386 -bt=nt -l=nt_win -fe=rgnbegin.exe rgnbegin.c
```

The results are from Windows 98 SE in 86Box, `childrgn.c`'s with a
Voodoo3 and the others with the standard card, run as
`docs/guest-probes.md` describes:

```sh
rust-dos-lock shared --name guest-probe-childrgn -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put CHILDRGN.EXE='C:\CHILDRGN.EXE' --run 'C:\CHILDRGN.EXE' \
    --log 'C:\CHILDRGN.LOG' --done done \
    --out fixtures/probe-window-region/results-win98se-86box.txt
```
