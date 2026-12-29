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

The two-task history probe uses the same Watcom and linker
options with class-history.c. Build CLSINIT.EXE and give its
identical copy the name CLSCHILD.EXE. Put both on a private
CD mounted at D: and launch D:\CLSINIT.EXE. Read C:\CLSHIST.TXT
after the child writes its last line.

The reference used an existing Windows 98 SE installation
booted from C: in rust-dos b38f7938d with a new, empty disk
overlay. The boot configuration was:

    [emulator]
    machine=svga_s3
    cpu=pentium_iii
    memsize=128
    voodoo=true
    voodoo_model=voodoo2
    voodoo_memory=12
    builtin_windows=false
    game_fixes=false

    [drives]
    C=WIN98SE.img -overlay EMPTY_OVERLAY_DIRECTORY -boot
    D=PROBE.iso cdrom

The log reported "[BOOT] Booting from drive C: at startup".
The output file was read from the overlay with the FAT reader.
The probe provides all streams, arguments and buffers. Windows
OLE's task records and its handling of those callbacks determine
the output.
It checks that a second task starts uninitialized, that an
OleInitialize/OleUninitialize pair leaves only that task able
to read, and that the caller's full CLSID stays unchanged after
the callback writes and before it returns. The paired build's
output matched every line.
