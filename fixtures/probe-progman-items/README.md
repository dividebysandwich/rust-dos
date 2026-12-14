# Program Manager groups on Windows 98 SE

Invention Studio's installer makes shortcuts by DDE and asks the player
to double-click one. This probe uses only its own disposable group and
shortcuts, on a private Windows 98 SE disk. It asks Explorer's PROGMAN
server to create and change a group, enumerates its list view and asks
for the item count after each operation. A double-click near the top
left of the list opens the one item, which starts the same program with
`/item` to leave a marker in the guest. The log records whether the
marker appeared.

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
the open window. The list's immediate parent on this installation is
ATL Shell Embedding. No handles, icons or system files are recorded.
