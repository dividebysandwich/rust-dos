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

`results-win98se-booted.txt` is supplemental: Windows 98 SE was
booted from an installed disk in rust-dos, not built-in Win32 or
86Box. The Windows version is `C0000A04`. Both names in LZ32 retain
the entire first block when a lock stops the second. The plain
source has read two blocks and reports -4. The packed source
keeps its LZ seek position and reports -2. Passing the current-process
pseudo-handle as output reports -1. The two names were not exposed
from KERNEL32 there.

The results contain only values observed by the probe from its own
data. Built-in Windows at `8cab7c0a6` matched all 36 LZ32 rows.
The independent 86Box attempt stopped at a Windows hardware setup
prompt before the probe ran. No 86Box reference output was collected.
