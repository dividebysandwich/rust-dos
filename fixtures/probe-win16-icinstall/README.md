# Win16 codec registration

Mario Teaches Typing 2 loads a Win16 library that calls MSVIDEO's
ICInstall with a callback and a type other than video. The probe uses
its own procedure and made-up handler. No game files are needed.

## Repeating the reference run

Build prb.c with Open Watcom 2.0 for Windows 3.1. From this directory,
after setting up the standard Windows 98 SE machine as in
[guest-probes.md](../../docs/guest-probes.md), run

```sh
wcl -bt=windows -l=windows -zW prb.c
rust-dos-lock shared --name icinstall -- python ../../tools/guest_probe.py \
    --kind windows --image w98se.img --put 'prb.exe=C:\PRB\PRB.EXE' \
    --run 'C:\PRB\PRB.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --out results-win98se-86box.txt
```

The reference ran in 86Box 6.0 on the standard machine. The probe
checks driver identity without logging handles. Its callback chooses
7 for the instance ID and 42 as the answer to message 16385.

## Results

The callback is idle during registration. ICInfo calls it with
ICM_GETINFO and a 296-byte ICINFO, and passes its output back. ICOpen
asks for information again, then sends DRV_OPEN with a 36-byte ICOPEN
containing the requested type, handler and mode. The callback can
reject the open. On success both ICSendMessage and DRV_CLOSE pass the
instance ID back to it. The video type and a made-up type both work.

The new video handler appears at index zero. One removal suffices after
a duplicate installation. Removal ignores case and succeeds even for
an absent entry. A null callback is accepted. Flag zero fails. A
nonexistent driver file can be listed by name but cannot be opened.
The probe sees no matching entry in either drivers section of SYSTEM.INI
after that installation. It does not test loading a real codec DLL.

## Further checks

The probe logs whether the driver's token is nonzero and the same as
the last one. It resets that comparison before opening two handles.
Their driver tokens agree even though the handles differ. The token
is distinct from the first handle and the module. The emulator picks
its own nonzero value.

ICGetInfo passes a cleared header with size 296 to the callback, even
after the probe fills the size and type with other values. The probe
checks capacity 296 and a short capacity of 16. The callback also gets
the first argument of _ICMessage and all four original far pointers
in the 24 bytes of _ICDecompress. Both calls return its answer of 43.

When the callback returns zero to ICM_GETINFO, the entry is still
found and can open. ICInfo reports ICM version 1.04. A second install
for the same key replaces the first procedure. The lines marked
`second` identify the replacement. After removal, lookup fails but
writes the header and empty strings. The probe checks the first byte
of each string and the DWORD beyond the structure. It makes no claim
about padding after a string's terminator. The last FreeLibrary of
MSVIDEO drops the registration.

The regression program in `tests/win16/win16_vfw_tests.rs` checks the
callback messages and instance IDs. The probe exercises the extra
entry points and output buffers on the reference system.
