# What an INT 3 at level 0 does with no debugger loaded

Airline Tycoon ended on the built-in Windows as its title screen
finished loading, with "exception 03h in the system". The game writes
`VXFLAT.VXD` to the temporary folder and loads it with
`CreateFileA("\\.\...")`. The VxD's control procedure starts its
handler of W32_DEVICEIOCONTROL with an INT 3, and the built-in Windows
ended the program at any exception at level 0. The question was what a
real Windows 98 SE does with that INT 3 when no debugger is loaded.

`ring0int3.c` reads the IDT's base with SIDT and writes a gate of its
own into vector 59h: a 32-bit interrupt gate of DPL 3 to selector 28h,
VMM's flat code segment, as SafeDisc 2.30's code does. Windows 98 leaves
the IDT writable from level 3. The probe raises the vector with INT, and
its code runs at level 0: it sets a flag, runs INT 3, sets a second flag
and returns with IRETD. The probe puts the gate back and logs both
flags and the code's CS.

`build.sh` builds `R0INT3.EXE` with Open Watcom (`WATCOM` set to its
folder). `tools/guest_probe.py` ran it on Windows 98 SE in 86Box from
`WIN.INI`'s `run=` line, as `C:\R0INT3.EXE` with no arguments.
`results-win98se-86box.txt` is its log, `C:\INT3.TXT`. To run it
again, with `w98se.img` the installed image that
[guest-probes.md](../../docs/guest-probes.md) makes:

    rust-dos-lock shared --name guest-probe-ring0-int3 -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-ring0-int3/R0INT3.EXE='C:\R0INT3.EXE' \
    --run 'C:\R0INT3.EXE' --log 'C:\INT3.TXT' --done done \
    --out fixtures/probe-ring0-int3/results-win98se-86box.txt

What Windows 98 SE does: the code ran at level 0 (CS 28h), and the INT
3 returned to the next instruction. The program went on and ended
normally. The IDT's base in the log is an address, which can change
from one machine or run to the next.

The same program on rust-dos's built-in Windows at bc83f6175 logged
the first three lines and ended at the INT 3, with "exception 03h in
the system". With this change it goes on, as on Windows 98 SE.
