# Anonymous pipes on Windows 98 SE

The Greek edition of My Amazing Human Body starts InstallShield, which
calls CreatePipe as it prepares Java. This probe checks how Windows lets
a parent and a child exchange bytes through a pipe. See also
[the KERNEL32 probe](../probe-kernel32-win98/) for PeekNamedPipe,
including the difference between peeking and reading at EOF.

From the repository root in an x86 Visual Studio 2022 developer prompt,
with an existing output folder and Python on PATH, run

```bat
call fixtures\probe-win98-pipe\build.cmd %OUT%
```

From the repository root with RUST_DOS_86BOX set, run

```sh
rust-dos-lock shared --name pipe-probe -- python tools/guest_probe.py \
    --kind windows --image w98se.img --put "$OUT/pipe.exe=C:\PRB\PIPE.EXE" \
    --put "$OUT/pipecon.exe=C:\PRB\PIPECON.EXE" \
    --run 'C:\PRB\PIPE.EXE' --log 'C:\PRB\PIPE.TXT' --done done \
    --out fixtures/probe-win98-pipe/results-win98se-86box.txt
```

The results are from Windows 98 SE on the standard machine in 86Box 6.0
(build 9001). The probe writes no handle numbers. It uses 1234 for an
unchanged last error and 999 for an untouched byte count. In the I/O
rows, n is the count and value the first byte in the buffer, initially
zero. Both ends have type 3. The wrong end gives error 5 and zero bytes.
A duplicate can still write after the original closes. A read drains the
remaining bytes after the last writer closes, then fails with error 109
and zero bytes. A write with no reader fails the same way.

The child sleeps before writing Z through standard output. The parent
closes its own writer and reads Z, then gets error 109 after the child
exits. The child's exit code gives the type of its standard output.

For the inheritance rows read n as four decimal digits, with leading
zeros. The digits indicate an inheritable pipe at creation, which handle
was passed (0 original, 1 private duplicate, 2 inheritable duplicate),
CreateProcessA's inherit flag and STARTF_USESTDHANDLES. The tens digit
of value gives the file type at the original handle in the child and
the units digit gives its standard output type. Without redirection
only inheritable handles pass. An explicit standard stream reaches the
child even with general inheritance off. Its handle can happen to have
the original number, so the pair rows leave gaps to tell these apart.

In the pair rows n gives three digits. They say whether the parent gave
the same handle for stdout and stderr, whether the pipe and duplicate
were private and whether CreateProcessA enabled inheritance. Private
pipes here have an explicit SECURITY_ATTRIBUTES with bInheritHandle
false. A value of 1 selects a console child and 0 a GUI child. The
child returns the sum of these flags.

| Flag | Observation |
| ---: | --- |
| 1, 2 | stdout, stderr have the original handle numbers |
| 4 | stdout and stderr have distinct numbers |
| 8, 512 | An inheriting grandchild finds a pipe at that stdout, stderr number |
| 16, 32 | Closing stdout succeeds, writing to stderr afterwards succeeds |
| 64, 128 | The child finds a pipe at the parent's stdout, stderr number |
| 256 | The child's stdout is a pipe |
| 1024, 2048 | stdout, stderr equal GetStartupInfoA's values |
| 4096, 8192 | The two inheriting grandchildren have a pipe as stdout |
| 16384, 32768 | A non-inheriting grandchild finds a pipe at the child's stdout number, has a pipe as stdout |
| 65536, 2097152, 4194304 | After redirection to NUL, an inheriting grandchild finds a pipe at the former stdout, stderr, stdin number |
| 131072, 262144 | GetStartupInfoA returns the parent's stdout, stderr numbers |
| 524288 | The child read the parent's Q from stdin |
| 1048576 | SetStdHandle and GetStdHandle agreed on NUL for all three streams |

Windows keeps an inherited handle at the original number. Without
inheritance it gives each stream a fresh, inheritable handle even when
both use the same parent handle. GetStartupInfoA still gives the
parent's values. A GUI grandchild gets redirected stdout even with
neither STARTF_USESTDHANDLES nor general inheritance. The probe checks
file types at the given numbers. It does not identify a pipe by type
alone. The write after close tests that the handles are independent.

In the implicit rows the middle process starts a grandchild without
STARTF_USESTDHANDLES, using n as its inheritance flag. Three separate
pipes carry input I, output O and error E. The grandchild returns bits
1, 2 and 4 for matching the middle process's stdin, stdout and stderr
numbers, 8, 16 and 32 for finding a pipe on each, 64 for reading I and
128 and 256 for writing O and E. The original process checks that O and
E arrived on the correct pipes (value bits 1 and 2). Both cases pass
data, and only the inheriting grandchild keeps the same numbers.

WaitForSingleObject, WaitForMultipleObjects and MsgWaitForMultipleObjects
fail on a pipe with error 6, even with data available or the writer
gone. Their Ex variants also reject pipes. In mixed waits n is the
pipe's index next to a signalled event, and value selects wait-all.
Both orders fail for either end. Peeking with a NULL buffer copies zero
bytes and reports one available. With the peer closed, a zero-byte read
or write succeeds.

The copy rows vary the writer bit (1), inheritance (2) and closing the
source (4) in n. Closing the source sets last error to zero. Moving a
reader preserves its queued bytes. Moving a writer to a suspended child
and back leaves the returned handle usable. The old handles fail with
error 6 and zero bytes. In the invalid rows value selects 0x1234 (0 to
3) or INVALID_HANDLE_VALUE (4 to 7), with bit 0 for writes and bit 1
for OVERLAPPED. Rows 8 and 9 pass those handles to WriteConsoleA. All
clear the count and give error 6.

The io-error rows use a valid event (value 0 to 7, with bits 1 for
write, 2 for OVERLAPPED and 4 for a NULL buffer). WriteConsoleA uses
the event in row 12. All give error 5 except reads to NULL, which give
87. Rows 8 to 11 combine OVERLAPPED and NULL on the pipe in the order
read, write, read on the writer and write on the reader. The last gives
error 5 and the rest give 87. All clear the count.

For console, overlap and null, the tens digit of value selects writing
and the units digit selects the wrong end. Remaining gives the queued
count in ret and the test character in n. ReadConsoleA gives error 6
without touching the count. WriteConsoleA gives error 6 on the writer
and 5 on the reader, clearing the count. An OVERLAPPED gives error 87
on the correct end and 5 on the wrong one, leaving the event unsignalled
and both internal fields alone. A NULL destination gives error 87 on
either end. A NULL source writes one byte on the writer. The probe
checks only whether that byte was zero. The emulator models the source
with its own guest low memory. That choice has no evidence yet (#4249).
The Windows 98 SE results in tests/win32/data/win98-first-megabyte.txt
show that an application read at zero faults, so this probe cannot
compare the two bytes directly.

The crt row is a separate check of MSVCRT.DLL, tracked in #4247. The
child reads Y through _read on descriptor 0 and writes it through _write
on descriptor 1. Its exit code gives the write count, n the number read
by the parent and value the byte the parent received.

For each requested size n a second thread writes 131072 bytes. The main
thread gives it time to fill the pipe, peeks at the available byte count
(value), then reads until it has all the bytes. A zero size yields 4096
bytes available, and 64 and 8192 give the requested size. The count at
the peek can be smaller if the writer has not run yet. Before draining,
the thread is still active (259). The drained and writer rows give the
thread result in ret and the total read and written in value. In the
last run the reader closes with the buffer full. The write succeeds
with a short count of 64.
