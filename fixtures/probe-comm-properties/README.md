# GetCommProperties on Windows 95 and 98 SE

Monaco Grand Prix Racing Simulation 2 looks up GetCommProperties by name
while loading. This probe checks the export and what a program that calls
it receives for a local serial port. It ran in 86Box 6.0 on Windows 98
SE, on the standard machine of tools/guest_probe.py, and on Windows 95
OSR2.5, with `--set Video.gfxcard=voodoo3_3k_pci`, the card that system
was installed with. The two logs differ only in the version.

Run build.cmd in this folder with Open Watcom set up. From the repository
root, with RUST_DOS_86BOX set, run the following in a shell with the
installed Windows 98 SE image in the current folder.

~~~
rust-dos-lock shared --name comm-properties -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-comm-properties/props.exe=C:\PROPS.EXE' \
    --run 'C:\PROPS.EXE' --log 'C:\PROPS.TXT' --done done \
    --out fixtures/probe-comm-properties/results-win98se-86box.txt
~~~

The output records 20 DWORDs filled with AB bytes before each call. The
short and long cases also set COMMPROP_INITIALIZED and declare 8 and 80
bytes respectively. Windows writes 64 bytes on success in all cases,
leaving the last error alone. The 12th and 13th DWORDs report transmit
and receive queue sizes, initially 0 and 4096, then the requested sizes
in that order after SetupComm. Invalid, ordinary file and closed handles
fail with error 6 and leave the buffer untouched.

COM2 returns the same record as COM1, both on opening the port and after
resizing. These are the defaults and queue sizes the integration test
checks on COM2. The short case changes the declared length only. All
calls here supply 80 writable bytes, so these results do not establish
how Windows handles a null or inaccessible destination.

Closing a port and opening it again puts its queues back to 0 and 4096.

SetupComm took each receive queue tried, from 1 to 100000 bytes, and
GetCommProperties gives it back exactly. The `sequence` cases each open
the port anew. A transmit queue can be changed for a larger, a smaller or
an equal one, and asked for after calls that asked for none. Once a call
has taken one away with a size of 0, each later one that asks for a
transmit queue fails with error 6, though it sets the receive queue.
After two such calls, a write of 4 bytes with a timeout of a second fails
with error 1121 and writes none. A write with the queue taken away and no
call after it wasn't tried. The built-in port still writes (#5747).

The name resolves. The reference DLL's PE ordinal is 326 according to
src/win32/ordinals/kernel32_dll.txt. GetProcAddress by number on KERNEL32
returns NULL with error 50 (ERROR_NOT_SUPPORTED) for every ordinal from
1 to 1000, with a name on Windows 98 SE or without, and for 0, 5000 and
65535. `ord16.c` asks from a 16-bit program with GetProcAddress32W, and
gets 0 for each of its seven ordinals, but GetVersion's address by its
name; its logs are `results-ord16-*`. They are the same on both systems,
the version included, as KERNEL's GetVersion is. It asks no other DLL, so
it says nothing about ordinals there. These probes never call a numeric
lookup's result.
