# VerFindFileA in Windows 98 SE

Jane's F-15 Setup asks for the current and destination directories of
a shared file before installing it. Its destination application
directory already exists. The probe creates its own directories and
files, calls VERSION.DLL with the same argument shapes, and records the
return bits, both output lengths, and the text or sentinel left in each
buffer.

The reference is Windows 98 SE on the standard 86Box Windows guest
(AOpen AX6BC, Pentium II 350 MHz, 128 MB). Build both probes with
Open Watcom 2.0 from this folder, with `WATCOM` set to its installation:

```sh
sh build.sh
```

Run the probes from the repository root with an installed Windows 98 SE
image:

```sh
rust-dos-lock shared --name probe-ver-find-file -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-ver-find-file/VFP.EXE=C:\PRB\VFP.EXE' \
    --run 'C:\PRB\VFP.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --out fixtures/probe-ver-find-file/results-win98se-86box.txt

rust-dos-lock shared --name probe-ver-find-file16 -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-ver-find-file/VFP16.EXE=C:\PRB\VFP16.EXE' \
    --run 'C:\PRB\VFP16.EXE' --log 'C:\PRB\PRB16.TXT' --done done \
    --out fixtures/probe-ver-find-file/results-win16-win98se-86box.txt
```

With a valid application directory and an absent file, the current
directory is empty with length 1 and the result includes
`VFF_CURNEDEST`. The shared destination is `C:\WINDOWS\SYSTEM`.
The private destination is the supplied application directory. An
absent or invalid application directory returns `VFF_BUFFTOOSMALL`
and leaves the caller's strings and lengths alone. The Windows
directory argument does not affect the results in the cases exercised.

For a shared file in Win32, a readable Windows directory copy wins
over the system and application directories. For a private file, the
application directory wins over Windows and the system directory.
The explicit directory checks skip copies that cannot be opened for
shared reading. A relative application path can be the destination
without preceding Windows or System during lookup. An existing file
path is also accepted as an application path. In the
fallback, the current directory wins over the executable directory
and PATH, in that order. A locked copy in the current directory
stops that search before either later location.

A short output buffer retains its contents and receives the required
length. A short destination yields only `VFF_BUFFTOOSMALL`. A short
current buffer with a usable destination adds `VFF_CURNEDEST`.
The period-filled output shows bytes that the call left alone. The
destination's reported length includes a final backslash even when
the output omits it. The current directory of a file at the root
retains its final backslash.

`VER.DLL`'s 16-bit `VerFindFile` writes two-byte lengths, leaving the
adjacent sentinel words alone. It uses the system destination for
a shared file even when the application directory is missing or
omitted. For a private file, it returns the supplied application
directory even when it does not exist. An empty application directory
writes an empty destination, and a NULL directory leaves the
destination buffer alone and reports length 1. The Win16 forward-slash
case retains the supplied spelling.

`paths.c` has a separate Win32 run. It sets and verifies the current
working directory, sets PATH, and gives conflicting copies distinct
locations. Use the Win32 command above with `VFPPATH.EXE` as the host
file and `results-paths-win98se-86box.txt` as the output.

The private lookup tries the resolved application path before Windows,
including dot, dot-slash, named relative, rooted and drive-relative
paths. The destination keeps the caller's relative spelling and its
reported length includes a final backslash. In the fallback search,
an unreadable current directory copy takes precedence over readable
copies in the executable directory and PATH.
