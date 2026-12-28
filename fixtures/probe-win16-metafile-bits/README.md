# Win16 metafile handles

AlienTic uses a metafile to draw its first window. Visual Basic loads
the picture into a Win16 global block and calls GDI's SetMetaFileBits.
The probe builds a small memory metafile that sets a pixel to red.

On Windows 98 SE in 86Box, SetMetaFileBits and SetMetaFileBitsBetter
(ordinal 196) give back the original handle for the tested memory and
disk-type headers. They reject the wrong type, an eight-word header,
an empty short block and NULL. The same memory metafile plays and
returns its original block through GetMetaFileBits. DeleteMetaFile
frees the block. The valid raw block also works without first calling
a setter. GetMetaFileBits and DeleteMetaFile reject the invalid raw
block, and the block stays allocated.

The recorded heap lengths include Windows 98's allocation rounding.
Compare the handle relationships, pixel, results and whether a size
goes to zero. The low byte of GlobalFlags is already zero before the
setter in the repeated-lock case on this reference system.

The boundary probe, metacase.c, finds that Win16 accepts a selector
and other low-bit aliases of the global handle for Set, Get, Play
and Delete. The setters and getter preserve the supplied alias.
Play rejects an invalid DC, records into a metafile DC and reads
memory records even if mtSize ends inside a record. In a disk
descriptor the path starts at byte 32. Play reads the file each
time and reports success with no drawing when it is missing.

Build with OpenWatcom, its tools on PATH and INCLUDE pointing to its
h and h/win directories.

```sh
wcl -q -ml -2 -bt=windows -l=windows -zW metabits.c
rust-dos-lock shared --name win16-metafile-probe -- \
    python tools/guest_probe.py --kind windows --image WIN98SE.img \
    --put 'metabits.exe=C:\METABITS.EXE' --run 'C:\METABITS.EXE' \
    --log 'C:\METABITS.TXT' --done done --out results-win98se.txt
```

For the boundary probe, substitute metacase.c, METACASE.EXE and
METACASE.TXT in the same commands and use results-boundaries-win98se.txt.
