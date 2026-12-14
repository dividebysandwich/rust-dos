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
the units digit gives its standard output type. Without explicit standard
handles the GUI child sees only inheritable handles. An explicit standard
handle reaches it even with general inheritance off.

Waiting on either pipe handle fails with error 6, even when data is
available or the writer is gone. Peeking with a NULL buffer copies zero
bytes and reports one available. With the peer closed, a zero-byte read
or write still succeeds.

For each requested size n a second thread writes 131072 bytes. The main
thread gives it time to fill the pipe, peeks at the available byte count
(value), then reads until it has all the bytes. A zero size yields 4096
bytes available, and 64 and 8192 give the requested size. The count at
the peek can be smaller if the writer has not run yet. The drained rows
show the writer's return value and the total read.
