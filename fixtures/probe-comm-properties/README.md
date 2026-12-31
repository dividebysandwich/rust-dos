# GetCommProperties on Windows 95 and 98 SE

Monaco Grand Prix Racing Simulation 2 looks up GetCommProperties by name
while loading. This probe checks the export and what a program that calls
it receives for a local serial port. It ran in 86Box 6.0 on Windows 98
SE, on the standard machine of tools/guest_probe.py, and on Windows 95
OSR2.5, with `--set Video.gfxcard=voodoo3_3k_pci`, the card that system
was installed with. The two logs are the same.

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

SetupComm takes any receive queue from 1 to 100000 bytes, and
GetCommProperties gives it back exactly. A transmit queue can be set
once: after a call that takes it away again (0), each later one that asks
for a transmit queue fails with error 6, though it sets the receive
queue. The built-in SetupComm always succeeds (#5747).

The name resolves. The reference DLL's PE ordinal is 326 according to
src/win32/ordinals/kernel32_dll.txt. GetProcAddress by number on KERNEL32
returns NULL with error 50 (ERROR_NOT_SUPPORTED) for 1, 2 and 35, which
have no names on Windows 98 SE, and for 326, 419 and 476, which have. No
ordinal from 315 through 340 resolves to the named address. This probe
never calls a numeric lookup's result.
