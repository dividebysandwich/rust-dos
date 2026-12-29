# Win16 memory-backed storage

Build the probe with the Open Watcom Win16 compiler.

    wcl -q -bt=windows -l=windows -ml -fe=LOCKBYTE.EXE lockbytes.c

Run the probe on Windows 98 SE in 86Box 6.0 build 9001 using a copy
of the installed system disk. Read C:\LOCKBYTE.TXT after its final
done line.

The probe creates a lock-bytes object with and without a global
handle, reads and writes it, changes its size, and releases it.
It sets the file's class and writes a named stream, commits them,
and reads the compound file signature through the memory object.
The probe reads the payload before Commit and checks the global
block size after Release. Reopening checks the class, payload, and
backing object's reference count.

Build stream-global.c as STRM16.EXE and read STREAM16.TXT. It
checks an IStream on a Win16 global block, including independent
clone positions, short reads and duplication of ANSI clipboard
bytes.
