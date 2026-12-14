# Program Manager groups on Windows 98 SE

Invention Studio's installer makes shortcuts by DDE and asks the player
to double-click one. This probe uses only its own disposable group and
shortcuts, on a private Windows 98 SE disk. It asks Explorer's PROGMAN
server to create and change a group, enumerates its list view and asks
for the item count after each operation. A double-click near the top
left of the list opens the one item, which starts the same program with
`/item` to leave a marker in the guest. The log records whether the
marker appeared. The program deletes that marker and sends Home and
Enter to check keyboard activation as well.

Run `build.cmd` from a build folder in a Visual Studio 2019 x86 developer
prompt. Run from the repository root with the resulting group.exe and
the standard machine in [guest-probes.md](../../docs/guest-probes.md).

```sh
rust-dos-lock shared --name guest-probe-progman -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'build/group.exe=C:\GROUP\GROUP.EXE' \
    --run 'C:\GROUP\GROUP.EXE' --log 'C:\GROUP\GROUP.TXT' --done done \
    --out fixtures/probe-progman-items/results-win98se-86box.txt
```

On Windows 98 SE in 86Box, the group contains a visible SysListView32
with a large image list. Each AddItem adds an entry, and DeleteItem
and ReplaceItem each remove one. Reopening with ShowGroup shows the
remaining entry after the group window was closed. DeleteGroup closes
the open window. Both a double-click and Enter start the shortcut.
Resizing the window to 230 by 220 and adding entries up to six shows a
vertical scroll bar, gone when empty. Deleting and immediately creating
the group, together or in two requests, leaves an empty group visible.
Creating and then deleting it together leaves no group window. This
last case can also cause Explorer to report an inaccessible folder, so
the probe checks it last. The list's immediate parent on this
installation is ATL Shell Embedding. No handles, icons or system files
are recorded.
