# ShowCursor counts on Windows 98 SE

The probe makes a foreground window, puts the arrow over it, and raises
its queue's count to 1. A worker thread then hides the cursor twice,
reads `GetCursorInfo`, and exits. Next, a new process hides the cursor
twice and exits. The parent records its own count and the pointer's
visibility between these calls.

Run `build.cmd OUT` in a Visual Studio 2019 x86 developer command prompt.
This builds the probes in an existing output directory without the C
runtime and sets their PE subsystem version to 4.0.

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

## Which queue controls the pointer

`owner.c` opens two side-by-side windows on separate threads. The front
window's count is zero. The background window hides the cursor twice.
The probe moves the pointer over each window and the bare desktop,
including a move over the background window while the foreground
window has mouse capture. It records foreground ownership and
`GetCursorInfo`'s visibility at each point.

    rust-dos-lock shared --name guest-probe-cursor-owner -- \
        python tools/guest_probe.py --kind windows --image w98se.img \
        --put OUT/OWNER.EXE='C:\PRB\OWNER.EXE' --run 'C:\PRB\OWNER.EXE' \
        --log 'C:\PRB\OWNER.TXT' --done done --out results-owner-win98se-86box.txt

On the same Windows 98 SE machine, the pointer is hidden only over
the background window. Capture changes where mouse messages go. The
visibility flag still follows the window under the pointer. On main
`d8778aae4`, the worker's calls hide the pointer everywhere.
