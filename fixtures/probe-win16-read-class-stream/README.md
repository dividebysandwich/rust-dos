# Win16 ReadClassStm

Use Open Watcom to build the probe for 16-bit Windows.

    wcl -q -2 -bt=windows -ml -zW -zu -l=windows -fe=CLSSTM.EXE class-stream.c ole2.lib compobj.lib storage.lib
    wrc -q -31 -t CLSSTM.EXE

Run it on a Windows 98 SE disk with `tools/guest_probe.py`, as
described in `docs/guest-probes.md`. Put `CLSSTM.EXE` in `C:\PRB`,
run it and wait for `done` in `C:\PRB\CLSSTM.TXT`.

The program reports initialization checks, reads from two memory
streams and calls through a custom IStream. The custom stream varies
the byte count and return value, and records the destination pointer
and the output bytes before and after the callback. The probe also
checks null arguments and a stream without QueryInterface.
The message-filter result is a control
from before initialization. When comparing only ReadClassStm, compare
its lines and leave out the separate CoRegisterMessageFilter result.
