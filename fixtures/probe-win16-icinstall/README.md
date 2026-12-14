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
reports only whether driver handles are nonzero. Its callback chooses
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
