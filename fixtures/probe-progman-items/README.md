# Program Manager groups on Windows 98 SE

Invention Studio's installer makes shortcuts by DDE and asks the player
to double-click one. This probe uses only its own disposable groups and
shortcuts, on a private Windows 98 SE disk. It asks Explorer's PROGMAN
server to create and change a group and queries its list on return and
after pumping messages for 5.2 seconds. Those two samples don't rule
out transient windows or predict when another machine will repaint.

Run `build.cmd` from a build folder in a Visual Studio 2019 x86 developer
prompt with Python on PATH. It creates two solid icons, a program with
both icons as resources, the same program without any, a client that
imports only KERNEL32 and USER32 and four variants of the ordering
probe. Run from the repository root with the resulting executables
and the standard machine in [guest-probes.md](../../docs/guest-probes.md).
Use a fresh image copy for each run. All four ordering programs use the
same guest file name.

```sh
rust-dos-lock shared --name guest-probe-progman -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'build/group.exe=C:\GROUP\GROUP.EXE' \
    --put 'build/bare.exe=C:\GROUP\BARE.EXE' \
    --run 'C:\GROUP\GROUP.EXE' --log 'C:\GROUP\GROUP.TXT' --done done \
    --out fixtures/probe-progman-items/results-win98se-86box.txt
rust-dos-lock shared --name guest-probe-progman-thin -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'build/thin.exe=C:\GROUP\THIN.EXE' \
    --run 'C:\GROUP\THIN.EXE' --log 'C:\GROUP\THIN.TXT' --done done \
    --out fixtures/probe-progman-items/thin-win98se-86box.txt
rust-dos-lock shared --name guest-probe-progman-order -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'build/order.exe=C:\GROUP\ORDER.EXE' \
    --run 'C:\GROUP\ORDER.EXE' --log 'C:\GROUP\ORDER.TXT' --done done \
    --out fixtures/probe-progman-items/order-win98se-86box.txt
rust-dos-lock shared --name guest-probe-progman-focus -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'build/focus.exe=C:\GROUP\ORDER.EXE' \
    --run 'C:\GROUP\ORDER.EXE' --log 'C:\GROUP\ORDER.TXT' --done done \
    --out fixtures/probe-progman-items/focus-win98se-86box.txt
rust-dos-lock shared --name guest-probe-progman-batch -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'build/batch.exe=C:\GROUP\ORDER.EXE' \
    --run 'C:\GROUP\ORDER.EXE' --log 'C:\GROUP\ORDER.TXT' --done done \
    --out fixtures/probe-progman-items/batch-win98se-86box.txt
rust-dos-lock shared --name guest-probe-progman-four -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'build/four.exe=C:\GROUP\ORDER.EXE' \
    --run 'C:\GROUP\ORDER.EXE' --log 'C:\GROUP\ORDER.TXT' --done done \
    --out fixtures/probe-progman-items/four-win98se-86box.txt
```

## What the log checks

- The first and second shortcuts run the probe with different arguments.
  Each run appends one byte to its own counter file. Both start at zero.
  Double-clicking an empty spot leaves both at zero. Double-clicking
  item 1 increments only the second. Enter increments it again after
  deletions moved the selected item to index 0, without a Home key.
- The item queries compare the labels with the probe's own titles.
  Before selection, the center of the first icon matches the target's
  red icon and the second matches the explicit green icon at index 1.
  Selection changes the color. The target named Third has no resources
  and appears at index 3 after Spare.
  Its icon paints and its image index matches SHGetFileInfo's fallback.
  Only comparisons are recorded, never pixels or icon data.
- The 32 by 32 normal image list belongs to a visible SysListView32
  inside ATL Shell Embedding. The list fills that parent, less its
  scroll bar. Explorer also has a toolbar, status bar and Web View.
  The built-in shell reserves their space without drawing them. The
  first probe checks two regular widths and one small window. At the
  smallest size the list scrolls for one and six items but not when
  empty. The icon rectangle measures 48 by 36, on a 75 by 75 grid.
- The list can still have the previous item count when DDE returns.
  After the changes settle, the selection and focus follow the same
  item through additions, repeat shows, a second group's edits and
  deletions. The survivor stays at index 0 as new shortcuts arrive.
  Replacing the last item leaves an empty list. Reopening
  a populated group focuses item 0 without selecting it.
- Recreating a populated group in the same request as deletion leaves
  an empty group visible. Immediate recreation in another request also
  leaves the group visible. Deletion alone closes it. Creating and
  then deleting the group in one request leaves no group in either
  sample. The foreground dialog check records only the window class,
  without identifying its contents.

## Client without a message pump

The thin client sleeps after each request. The list is absent on
return from CreateGroup and visible after Sleep. Adding an item gives
the old count on return and the new count after Sleep. COMCTL32 is
absent from the client's module list unless it explicitly loads it.
FreeLibrary removes it again, including while the group is open.

The thin client's ShowGroup after posting WM_CLOSE found no window at
either sample. The pumping client did see the reopened group. This
doesn't establish whether or when Explorer will reopen a window for
a sleeping caller. Unlike Explorer, the built-in outer window still
belongs to the installer, opens synchronously and needs the client to
dispatch close messages (#4098). List updates run when it pumps or
blocks. The probe checks the two sample points, not a deadline.

## Item order and layout

The ordering probe reports the six titles by number, First as 1, Second
as 2 and so on. It deletes First, then adds Sixth, Third, First, Fifth
and Fourth in one request. The open group kept Second first, followed by
the five additions in request order. The directory had Sixth before
Second. The reopened group listed Fifth, First, Fourth, Second, Sixth
and Third, in name order. This checks plain English titles only.

With the same height of 319, the view put the host below a top strip at
width 403 and beside a side panel at 404. The wide, short view still
had the side panel and the narrow, tall one still had the top strip.
At width 407 the host starts at 123, consistent with rounding the 30%
panel width inside the border to the nearest pixel.

The focus variant repeats the insertions without resizing. Removing
and immediately adding Third moved it to the end of the list. Adding
First, Fifth and First together made just two entries in that order.
Deleting Sixth and Fourth and immediately adding Fourth and Sixth put
both at the end in their new order. The directory order differed in
every case.

The batch variant starts with the same two items and deletes the first.
It adds two, three and four shortcuts to the survivor in turn, deleting
the additions between requests. The first two batches left focus unset.
Four additions focused item 0 without selecting it. Five at once did
the same in an empty group and with a survivor in the focus variant.
Five separate additions left focus unset. In the four-item variant,
four additions to an open, empty group also focused item 0 without
selecting it. Three additions to one survivor produced the same total
count but left focus unset. The built-in shell counts new links between
refreshes.
