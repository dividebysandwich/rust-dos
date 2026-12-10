# Short and version-4 docfiles on Windows 98 SE

`stgprb.c` is a Win32 program that makes docfiles with OLE32, opens
them again with StgOpenStorage, and logs what each call returns. It
makes an empty docfile and one with a 65536-byte stream `Data`. It
copies the second cut to 12288, 1536 and 512 bytes. It also writes an
empty docfile of version 4 (4096-byte sectors) by hand, as rust-dos's
OLE32 wrote them before #3642.

For each file it logs the header, StgIsStorageFile, StgOpenStorage,
EnumElements, OpenStream and a Read of 65536 bytes. On the cut copies
and the whole file it then reads at a list of positions, and calls
CopyTo from three positions. It opens three more copies cut to 12288
bytes to read and write, and calls Write, SetSize or CopyTo on them.

`build.cmd` builds `stgprb.exe` with Visual Studio 2019's x86 tools.
`tools/guest_probe.py` ran it on Windows 98 SE in 86Box, with
`C:\STGPRB\STGPRB.EXE` and its log `C:\STGPRB\STGPRB.TXT`.
`results-win98se-86box.txt` is Windows 98 SE's log, and
`results-rust-dos.txt` that of rust-dos at #3712's reviewed head, run
by the same script with `--no-86box --rust-dos`.

The copy with the stream has its FAT in sectors 0 and 2, its directory
in sector 1, and `Data` from sector 3. The 12288-byte copy holds
sectors 0 to 22, so 10240 bytes of `Data` and both FAT sectors. The
1536-byte copy holds sectors 0 and 1: no byte of `Data`, and only the
first FAT sector.

What Windows 98 SE does:

- **It writes version 3,** with 512-byte sectors. An empty docfile is
  1536 bytes. (While the docfile is open, the probe's CreateFile of it
  fails, which the log shows as "not there", probably because the
  docfile holds the file without sharing it.)
- **It refuses version 4.** StgOpenStorage fails with STG_E_OLDDLL
  (80030105h) and leaves the out pointer NULL. StgIsStorageFile still
  gives S_OK. rust-dos opens it, as a recorded difference: it wrote its
  own docfiles in version 4 until #3712, and those keep working.
- **It opens a file cut short** while the file holds its directory,
  and EnumElements and Stat give the stream its whole size. A file
  that lacks its directory fails with STG_E_READFAULT (8003001Eh): the
  512-byte copy.
- **Read** gives the bytes the file holds, with S_OK, and past them
  S_OK and a short count, 0 where it holds none: a Read of 16 bytes at
  10230 gives 10, at 10240 or 20000 gives 0. On the 1536-byte copy,
  whose stream runs through the FAT sector it lacks, every Read before
  the stream's end fails with STG_E_READFAULT and a count of 0. At or
  past the end a Read gives S_OK and 0.
- **CopyTo** reads 8192 bytes at a time. From 0 on the 12288-byte copy
  it copies 8192 bytes and fails with STG_E_READFAULT. From 4096 or
  6000, where the file holds less than 8192 bytes, it copies nothing
  and fails the same way. On the 1536-byte copy it fails at once.
- **Write** of 4 bytes at 20000 succeeds. The stream's size stays
  65536, and the bytes between the end of the file and the write read
  as whatever the disk held. Once the docfile is released, the file
  ends after the written bytes: opened again, `Data` reads 20004
  bytes.
- **SetSize(30000)** succeeds, and the file grows to hold the 30000
  bytes, which read back in full once it is opened again.

## How rust-dos's log differs

Each file is made by the system the probe runs on, so the two logs cut
different files. Windows 98 puts the stream's file's second FAT sector
at sector 2. cfb, which writes rust-dos's docfiles, puts it at sector
128 (80h), after the stream. rust-dos's 12288-byte copy so lacks that
FAT sector, as Windows 98's 1536-byte copy does, and follows the same
rule: every Read before the stream's end fails with STG_E_READFAULT,
and CopyTo fails at once. The unit test
`a_docfile_in_windows_layout_cut_short_reads_as_on_windows` builds a
file in Windows 98's layout and checks that rust-dos reads its 12288-,
1536- and 512-byte copies as Windows 98 does here.

The other lines that differ:

- While the empty docfile is open, rust-dos lets the probe's CreateFile
  open the file. Windows 98 holds it without sharing.
- The version-4 file opens on rust-dos, the recorded difference above.
- Bytes that a cut file lacks read as zeros on rust-dos. On Windows 98
  they read as what the disk held there (`first 07`, `first FD`).
- After WRITE, rust-dos writes the stream back whole, with zeros for
  the bytes the file lacked, so the file is 67584 bytes and `Data`
  reads 65536. Windows 98 leaves the file at 22052 bytes. cfb can't
  write a file that lacks sectors.
- SETSIZE's file needs one FAT sector on rust-dos, which writes the
  30000 bytes afresh, and two on Windows 98, which keeps the old
  sectors.
