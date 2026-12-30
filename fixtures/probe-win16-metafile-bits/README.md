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

The boundary probe, metacase.c, finds that Win16 accepts the four
low-bit aliases with the LDT bit set for Set, Get, Play and Delete.
The setters and getter preserve the supplied alias and the measured
low byte of GlobalFlags after GlobalLock or GlobalWire. Delete frees
the block through each accepted alias. The name SetMetaFileBitsBetter resolves
to ordinal 196.

Play rejects an invalid DC, keeps source object references when
recording into a DC that already contains an object, and reads
memory records whose first word follows mtSize. Play stops at EOF.
A nine-word header with version FFFFh and a ten-word header both
fail, while the initial probe covers versions 0100h and 0300h. These are
the two header versions specified in Microsoft [MS-WMF], sections
[2.3.2.2](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-wmf/d169108a-e3fe-436a-bb44-bea61a46ce56)
and [2.1.1.19](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-wmf/a161bbdd-3ca8-477c-a916-13f3bdff881b).

The native probe uses CreateMetaFile, CloseMetaFile and GetMetaFile
to prepare additional inputs for Play. It also makes full-size disk
descriptors directly. The path starts at byte 32. The 64-byte
caller block draws nothing. The 192-byte descriptor draws the
pixel. After the file is overwritten the native descriptor draws
the updated colour, and a missing file yields success with no
pixels drawn. The built-in reader limits disk data to the maximum
Win16 global allocation as a host resource limit. Issue #5605 tracks
the native minimum allocation, filename boundary and existing empty
files. The built-in reader supports the tested complete
descriptor layout and paths terminated inside it.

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

Use metadisk.c, METADISK.EXE and METADISK.TXT for the direct disk probe.
Its results-disk-win98se.txt covers a caller-supplied descriptor before
and after replacing and removing the file. The same program can run on
built-in Windows because it supplies the descriptor itself.

Use metaalia.c, METAALIA.EXE and METAALIA.TXT for the alias probe.
Results-alias-win98se.txt records the zero and nonzero returns from
both setters and the getter for each low-bit value.

Metabad.c tests files that declare seven or ten header words while
the descriptor keeps its nine-word header. Windows still draws the
pixel record starting at byte 18 in both cases. Build with the
normal flags for results-metabad-win98se.txt, and add
`-dHEADER_WORDS=10` for results-metaten-win98se.txt. Both runs use
METABAD.EXE and METABAD.TXT. Metatype.c keeps the descriptor and
changes the on-disk file type. Windows draws red for types 1, 2, 3
and 0, green for 0102h and blue for FFFFh. The high-bit cases use
distinct payload colors to show that Windows rereads the file. Use
METATYPE.EXE and METATYPE.TXT and compare results-metatype-win98se.txt.

Metapath.c tries to make an otherwise valid path whose terminator
would be at byte 192 of a disk descriptor. The native installation
could not create the directory with a 71-character path. The setup
result is in results-metapath-win98se.txt. Issue #5605 tracks the
path boundary.
