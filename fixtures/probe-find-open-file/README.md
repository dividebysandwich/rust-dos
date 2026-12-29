# What a search finds of a file that is still open

`FOPEN.EXE` changes files through open handles and looks at them with
INT 21h AH=4Eh and 4Fh, with the FCB calls AH=11h and 12h, and with
AX=5700h: before the change, after it, after a commit (AH=68h) and after
the close. It was written for #5235, which changes how a search of a host
folder keeps the sizes and times it has.

## Results

`results-msdos710-86box.txt` is the MS-DOS 7.10 of Windows 98 SE, started
from AUTOEXEC.BAT with no Windows running and no SHARE.
`results-msdos622-86box.txt` is MS-DOS 6.22, and
`results-msdos622-share-86box.txt` the same with SHARE loaded. Both ran
without SMARTDRV. All three ran in 86Box.

7.10 and 6.22 without SHARE give the same sizes, times, attributes and
errors in every case:

- A search shows what the directory entry on the disk has. A write, a
  file emptied by a write of 0 bytes and a time set with AX=5701h show in
  it after a commit, after the close, or after the close of a duplicate of
  the handle (AH=45h), and not before. Size, time, date and the archive
  bit then change together.
- That is the same for a new search and for one that comes to the file
  with FindNext, before or after the file was opened.
- AX=5701h also works through a handle opened for reading only.
- A file can be renamed or moved while it is open. A commit and the close
  of its handle then fail with error 6, and neither name's entry gets the
  data written.

With SHARE, the handle is invalid at once after the rename. What was
written before a rename in the same folder is then in the new name's
entry.

## Running it

`build.sh` builds the program with Open Watcom, and `run86.sh` runs it on
copies of an installed Windows 98 SE and an installed Windows for
Workgroups 3.11 on MS-DOS 6.22, whose CONFIG.SYS and AUTOEXEC.BAT it
replaces. The program runs in rust-dos too: it writes `C:\PRB\PRB.TXT`.
