# StgOpenStorage on short and version-4 docfiles, Windows 98 SE

`stgprb.c` is a Win32 program that makes docfiles with OLE32 and opens
them again with StgOpenStorage, and logs what each call returns. It
makes an empty docfile and one with a 65536-byte stream `Data`, copies
the second cut to 12288, 1536 and 512 bytes, and writes an empty
docfile of version 4 (4096-byte sectors) by hand, as rust-dos's OLE32
wrote them before #3642. For each file it logs the header, then
StgIsStorageFile, StgOpenStorage, EnumElements, OpenStream and a Read
of 65536 bytes.

Tiberian Sun's save list stopped on a save that rust-dos had left as an
empty version-4 docfile when the save failed (#3642).

`build.cmd` builds `stgprb.exe` with Visual Studio 2019's x86 tools.
`tools/guest_probe.py` ran it on Windows 98 SE in 86Box, with
`C:\STGPRB\STGPRB.EXE` and its log `C:\STGPRB\STGPRB.TXT`:
`results-win98se-86box.txt` is Windows 98 SE's log, and
`results-rust-dos-main.txt` that of rust-dos on main before #3642: it
wrote version 4, opened it, and refused the cut copies with
STG_E_FILEALREADYEXISTS (80030050h).

What Windows 98 SE does:

- **It writes version 3,** with 512-byte sectors. An empty docfile is
  1536 bytes. (While the docfile is open, the probe's CreateFile of
  it fails, which the log shows as "not there", probably because the
  docfile holds the file without sharing it.)
- **It refuses version 4.** StgOpenStorage fails with STG_E_OLDDLL
  (80030105h) and leaves the out pointer NULL. StgIsStorageFile still
  gives S_OK.
- **It opens a file cut short** while the file holds the directory:
  EnumElements gives the stream its whole size, and Read gives the
  bytes up to the first sector the file lacks, with S_OK and a short
  count (10240 of 65536 for the 12288-byte copy, whose stream starts
  at sector 3). A Read that gets no bytes gives STG_E_READFAULT
  (8003001Eh) and a count of 0. The 1536-byte copy lacks the second
  FAT sector, sector 2, and still opens, so the FAT is read as chains
  need it.
- **A file with only its header doesn't open:** STG_E_READFAULT.
- An empty docfile opens, and OpenStream of a stream it lacks gives
  STG_E_FILENOTFOUND (80030002h) with the out pointer NULL.
