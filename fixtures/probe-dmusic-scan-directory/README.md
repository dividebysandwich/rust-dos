# What DirectMusic registers when it scans a directory

The probe writes three minimal DirectMusic segments and an empty file
of its own. It scans for an absent extension, for the wrong class,
then for segments. It enumerates the result and loads each segment
using the returned descriptor. It repeats the same scan in uppercase,
then uses a wildcard to pick up a segment with a different extension.

Build with Open Watcom using `sh build.sh`. With Windows 98 SE and
DirectX 7 on the reference image, run `tools/guest_probe.py` under the
shared run lock on the standard 86Box Windows machine. Pass
`--put DMSCAN.EXE=C:\DMSCAN\DMSCAN.EXE`, `--run C:\DMSCAN\DMSCAN.EXE`,
`--log C:\DMSCAN\RESULT.TXT` and `--done done`.

Windows registers the matching files with their object GUIDs, class,
absolute filenames and file dates. Matching descriptors can then
load their objects. Scanning the same set again returns S_FALSE.
The wildcard adds the previously unseen segment ahead of the older
ones. A nonexistent extension, a class mismatch, and a leading dot
in the extension register nothing. GUID_DirectMusicAllTypes cannot be
used as the class to scan.

The probe also asks Windows to use the optional persistent scan cache.
Windows creates the requested file even when there are no new objects.
The LEGOLAND call supplies a null cache filename. This change covers
that path. The path that takes a cache file retains its existing
S_FALSE response and does not create the file.
