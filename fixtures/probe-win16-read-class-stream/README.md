# Win16 ReadClassStm

Use Open Watcom to build the probe for 16-bit Windows.

    wcl -q -2 -bt=windows -ml -zW -zu -l=windows -fe=CLSSTM.EXE class-stream.c ole2.lib compobj.lib storage.lib
    wrc -q -31 -t CLSSTM.EXE

Run from the repository root with the installed Windows 98 SE
reference disk and the standard Windows machine in 86Box 6.0,
as specified in docs/guest-probes.md. The machine is an AOpen
AX6BC with a Pentium II 350 and an S3 ViRGE PCI.

    python tools/guest_probe.py --kind windows --image WIN98SE.img \
        --put fixtures/probe-win16-read-class-stream/CLSSTM.EXE='C:\PRB\CLSSTM.EXE' \
        --run 'C:\PRB\CLSSTM.EXE' --log 'C:\PRB\CLSSTM.TXT' --done done

The program reports initialization checks, reads from two memory
streams and calls through a custom IStream. The custom stream varies
the reported byte count and status. It records whether the buffer
aliases the caller's CLSID and whether the caller's CLSID stays
untouched during the read. The probe checks null arguments, a
stream without QueryInterface, and whether the method calls
QueryInterface, AddRef or Release.

The message-filter result is a separate control before initialization.

Define CUSTOM_ONLY with -dCUSTOM_ONLY to exercise the custom stream
without depending on CreateStreamOnHGlobal. The corresponding
native cases are the same in both variants.
