# LZCopy and CopyLZFile on Windows 98 SE

`lzprobe.c` creates a deterministic file, either plain or as literal
bytes in an SZDD wrapper. It tests zero, one, 65535, 65536 and 65537
bytes, an invalid destination, and a lock at offset 49152 on a second
handle to the same file. The latter has a control without the lock,
using the same type of handles. The 65537-byte unlocked size test
first seeks to offset 7 in the source.

Build with `build.cmd` from the Visual Studio 2019 x86 developer
command prompt. Place `LZPROBE.EXE` in the guest at `C:\LZPROBE`.
It writes `C:\LZPROBE\RESULTS.TXT` and verifies the copied bytes.
An optional `POWEROFF` file in the same folder asks Windows to
shut down after the results have been flushed.

## The runs

`results-win98se-86box.txt` is the reference. Windows 98 SE
(`C0000A04`) ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed image whose hardware setup had finished. The probe ran from
`WIN.INI`'s `run=` line:

```
rust-dos-lock shared --name guest-probe-lzcopy -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-win32-lzcopy-wide/lzprobe.exe='C:\LZPROBE\LZPROBE.EXE' \
    --run 'C:\LZPROBE\LZPROBE.EXE' --log 'C:\LZPROBE\RESULTS.TXT' \
    --settle 18 --timeout 900
```

The log has no closing line, so the run ends once it has stayed the
same for `--settle` seconds. Nothing in it changes between runs.

`results-win98se-booted.txt` is supplemental: the same Windows 98 SE
booted from an installed disk in rust-dos. Its 39 lines are the same
as the 86Box log's.

## Results

- Both names in LZ32 keep the whole first block when a lock stops the
  second: the destination is 32768 bytes, and its offset is 32768.
- The plain source has read two blocks (source position 65536) and
  reports -4 (LZERROR_WRITE).
- The packed source keeps its LZ seek position (0) and reports -2
  (LZERROR_BADOUTHANDLE).
- Passing the current-process pseudo-handle as the destination reports
  -1 for an empty or one-byte source and writes nothing.
- Copies of 65535, 65536 and 65537 bytes return the full count, plain
  and packed. The plain source ends at the end of the file; the packed
  one reports the LZ position it had before the copy (7 after the seek).
- KERNEL32 exports neither name on Windows 98 SE.

The results hold only values the probe observed from its own data.
Built-in Windows at `a32f2ac94` matched all 36 LZ32 rows.
