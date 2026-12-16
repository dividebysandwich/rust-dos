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

The cache probe (`DMCACHE.EXE`) checks relative and absolute cache
names, a missing parent directory, empty filenames, repeated scans,
and scans from a new loader before and after a source file is deleted.
It reports file sizes and hashes for the cache files it asks the loader
to write. DirectX 7 writes a RIFF DMLC list of classes even when a scan
finds no new files. On reuse it still consults the current directory
contents. The probe also confirms that changing the search directory
preserves the old scan's objects when clear is FALSE and discards
the unloaded registrations when clear is TRUE.

The registration probe (`DMREG.EXE`) compares SetObject before and
after a scan, using files with the same object GUID in different
paths. It also checks two distinct classes with the same object GUID.
The old loader enumerates and resolves the GUID under the specific
class. The All Types selector returns no entries in this Win98 SE
DirectX 7 test.

The metadata probe (`DMDEEP.EXE`) distinguishes creation, access and
last-write times. The recorded descriptor contains the last-write
FILETIME. It also registers independently generated style, band, chord
map, DLS and MIDI files. Two authored segment lengths distinguish
whether GUID lookup after a scan or SetObject selects the matching
file. Fresh loaders select the scanned segment on GUID lookup with a
stream, GUID lookup with memory, and name lookup with memory. Another
case opens a named cache that a first loader made while scanning
segments. A fresh loader scanning styles replaces that file with its
style and default collection class records. The same cache bytes are
written when a later style scan finds no matches.

The lifetime probe (`DMLIFE.EXE`) checks fallback to the current
directory before SetSearchDirectory, including the bare filenames and
the order returned by that guest's FindFirstFile. It checks enumeration
and successful loading for separate paths sharing a GUID, invalid or
preexisting cache files, and which objects survive a search directory
change. The duplicate-path check records the GetObject return codes. Clearing preserves objects the loader already
cached and removes unloaded scan registrations and the unloaded
SetObject registration made after scanning.

Run the additional probes like DMSCAN, substituting their executable
names in `--put` and `--run`. Their native and built-in Windows outputs
are recorded beside the source.
