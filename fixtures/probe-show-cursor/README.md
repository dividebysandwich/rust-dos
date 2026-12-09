# ShowCursor counts on Windows 98 SE

The probe makes a foreground window, puts the arrow over it, and raises
its queue's count to 1. A worker thread then hides the cursor twice,
reads `GetCursorInfo`, and exits. Next, a new process hides the cursor
twice and exits. The parent records its own count and the pointer's
visibility between these calls.

Run `build.cmd OUT` in a Visual Studio 2019 x86 developer command prompt.
This builds `SHOW.EXE` in an existing output directory without the C
runtime and sets its PE subsystem version to 4.0.

    rust-dos-lock shared --name guest-probe-show-cursor -- \
        python tools/guest_probe.py --kind windows --image w98se.img \
        --put OUT/SHOW.EXE='C:\PRB\SHOW.EXE' --run 'C:\PRB\SHOW.EXE' \
        --log 'C:\PRB\SHOW.TXT' --done done --out results-win98se-86box.txt

The reference was Windows 98 SE (`C0000A04`) on the standard 86Box 6.0
machine in [guest-probes.md](../../docs/guest-probes.md). The log
contains only values the probe observed. With `--rust-dos` and
`--rust-dos-out`, the same probe ran on built-in Windows 98 SE on
main `d8778aae4`.

The worker and child each get -1 and -2, starting with their own count
of zero. The cursor over the parent's foreground window stays visible
through both sequences. The parent can hide it with its own call when
its count falls below zero and show it again by returning to zero.
Main instead applies the worker's and child's calls to the parent's
count and leaves the parent's cursor hidden.
