# VerFindFileA in Windows 98 SE

Jane's F-15 Setup asks for the current and destination directories of
a shared file before installing it. Its destination application
directory already exists. The probe creates its own directories and
files, calls VERSION.DLL with the same argument shapes, and records the
return bits, both output lengths, and the text or sentinel left in each
buffer.

The reference is Windows 98 SE on the standard 86Box Windows guest
(AOpen AX6BC, Pentium II 350 MHz, 128 MB). Build the probe with Open
Watcom 2.0 from this folder, with `WATCOM` set to its installation:

```sh
sh build.sh
```

From the repository root, using an installed Windows 98 SE image:

```sh
rust-dos-lock shared --name probe-ver-find-file -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-ver-find-file/VFP.EXE=C:\PRB\VFP.EXE' \
    --run 'C:\PRB\VFP.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --out fixtures/probe-ver-find-file/results-win98se-86box.txt
```

With a valid application directory and an absent file, the current
directory is empty with length 1 and the result includes
`VFF_CURNEDEST`. The shared destination is `C:\WINDOWS\SYSTEM`.
The private destination is the supplied application directory. An
absent or invalid application directory returns `VFF_BUFFTOOSMALL`
and leaves the caller's strings and lengths alone. The Windows
directory argument does not affect the results in the cases exercised.

A readable copy in the system directory takes precedence for a
shared file. Otherwise the application directory and other search
locations can supply it. An exclusive open disqualifies a copy.
A short output buffer retains its contents and receives the required
length. A short destination yields only `VFF_BUFFTOOSMALL`. A short
current buffer with a usable destination adds `VFF_CURNEDEST`.
The period-filled output shows bytes that the call left alone.
