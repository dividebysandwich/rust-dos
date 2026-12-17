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
The second procedure prints "second". When it reports the first key
in upper case, index one contains the upper-case value. Identical
keys occupy a single position. Opening by key still ignores case.

The reference lists nine installed codecs, ending with IV50. At the
end of video enumeration the header and driver filename match the
last entry. With zero type and the test FourCC as index, the probe
sees the IV50 header, empty name and description and a nonempty
filename. Only the video enumeration compares the filename itself.
The three "empty" checks test the first byte of each string for zero.
An unmatched type yields an empty video header. The emulator lists
its own available codecs, with IV50 after MSVC. It leaves the last
entry from that list or from additional SYSTEM.INI entries.

Flags 0 and 0x8000 fail without replacing an entry. Flags 3 succeed
without replacing an existing callback. By themselves they add a
visible entry that fails to open. With flags 0x8001 the second
callback replaces the first. Removal also works with flags 1.

The normal run removes a null procedure without looking it up. For
the separate lookup, repeat the command above on a disposable copy
with the extra argument `--put 'prb.c=C:\PRB\NULL.TAG'`, replacing
`--done done` with `--settle 12` and changing the output filename to
`results-null-win98se-86box.txt`. Only the presence of the tag is
checked. Windows 98 SE showed an application fault. The log stops at
the lookup marker, after installation succeeded and before the call
could print its result or the final "returned" marker.

ICLocate opens a decompressor and sends ICM_DECOMPRESS_QUERY with the
original pointers. When the explicit handler differs from the input
compression, it tries the explicit one first. If that DRV_OPEN fails,
it tries the input compression. Both tests supply an output format.
The probe also tries fast decompression and query rejection.
Enumeration calls ICM_GETINFO again. The number of these calls
depends on the installed codecs.

The child instance finds the parent's registration. The final
FreeLibrary sends DRV_CLOSE to two open callbacks in opening order.
After reload, lookup fails and both sending and closing with the old
handle give -8.

The regression programs in `tests/win16/win16_vfw_tests.rs` check the
last entry on wildcard lookup failure, the callback messages, both
words of the instance ID and the LONG result. For the word-sized
functions they check only AX.
