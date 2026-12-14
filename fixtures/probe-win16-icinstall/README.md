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
7 for most instance IDs and 0x2345002A for message 16385.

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

The probe compares driver tokens without recording handles. Two open
handles get distinct 32-bit instance IDs chosen by the procedure. They
share a nonzero token different from the first handle and the module.
The emulator chooses its own value. ICSendMessage passes both DWORDs
unchanged, including a far pointer. LONG results are hexadecimal.
_ICMessage forwards the arguments and _ICDecompress all 24 bytes,
including the last DWORD. DRV_CLOSE gets two zero arguments.

In ICOPEN the FourCCs are lower case. The version field matches the
high word of the original handler followed by the low word of the
original type. The check varies both the keys and their case. The
first DRV_OPEN parameter and the last four ICOPEN fields are zero.

ICInfo and ICGetInfo pass the caller's pointer to ICM_GETINFO. The
header starts with size 296 and ICM version 1.04. A callback can
change the flags, versions and name even when it returns zero.
ICInfo finds the entry then too. ICGetInfo passes capacities 296, 16
and 0. The destination is always large enough, filled with 0x5A before
each check. Even with capacity zero, the header and the three string
terminators change. The probe checks the DWORD beyond ICINFO and a
few bytes of padding. On the name line the pairs check the marker Q
(or an empty description or file) and whether the next byte kept the
sentinel. ICInfo changes the sampled padding, ICGetInfo preserves it
unless the callback wrote there. Unspecified padding isn't copied
from Windows.

The two procedures can report the same handler or distinct handlers.
The second procedure prints "second". The probe checks exact lookup,
zero type, enumeration, installing over MSVC, replacing a procedure
under an upper-case key and sending to the old handle after removal.
Flags 0 and 0x8000 fail without replacing an entry. Flags 3 succeed
without replacing an existing callback. With flags 0x8001 the second
callback replaces it. Removal also works with flags 1.

The optional argument `null` does an ICInfo after installing a null
procedure. On Windows 98 SE this stops the probe with an application
fault after the successful install. Use a disposable machine. The
normal run removes the null procedure without looking it up.

ICLocate opens a decompressor and sends ICM_DECOMPRESS_QUERY with the
original pointer. The probe tries a specific key, a default handler,
fast decompression and rejection. Enumeration calls ICM_GETINFO
again. The number of these calls depends on the installed codecs.

The child instance finds the parent's registration. The final
FreeLibrary sends DRV_CLOSE to an open callback. After reload, lookup
fails and both sending and closing with the old handle give -8.

The regression program in `tests/win16/win16_vfw_tests.rs` checks the
callback messages, both words of the instance ID and the LONG result.
For the word-sized functions it checks only AX.
