# Files open on a CD while the disc is changed

This probe was for #4382. The setup of SWAT 3: Tactical Game of the Year
Edition keeps `SETUP.EXE` on disc 1 open, asks for disc 2, asks for disc 1
again and then reads on from the open file. So does the setup of Soldier
of Fortune II, going by a player's report.

- `make_discs.py FOLDER` writes three discs. `a.iso` (label DISC_A) has
  `ONE.DAT` and `BOTH.DAT`, `b.iso` (DISC_B) has `TWO.DAT` and
  `BOTH.DAT`. `a2.iso` has disc A's volume descriptor and names, and other
  bytes in the files. Every 16 bytes of a file name the disc, the file and
  the offset. The files are of 2 MB, so that a part of them is in nobody's
  cache.
- `cdwin.c` is the Windows probe, `cddos.c` the one for DOS with MSCDEX.
  Both keep files of disc A open, and after each change seek and read in
  them: bytes that were read before, and bytes that never were. They write
  "disc B goes in" to the log and wait 25 seconds, in which the disc has to
  be changed.
- `cdmore.c` is a second Windows probe: sharing and attributes, and the
  drive with no disc. It starts with `c.iso` (DISC_C), which has a hidden
  file, an INI file and a folder too.

## The runs

Windows 98 SE, and its DOS mode with MSCDEX, ran in 86Box 6.0 on the
standard machine of [guest-probes.md](../../docs/guest-probes.md) with an
ATAPI CD-ROM drive. The discs were changed through 86Box's Media menu,
"Eject" and then the image. The logs are `results-win98se-86box.txt` and
`results-dos-mscdex-86box.txt`, with CRLF turned into LF.

`cdwin.c` and `cdmore.c` end with a read that Windows stops with a full
screen, so their logs have no "done" and `guest_probe.py` doesn't write
them: they were read from the machine's disk image while that screen was
up. `cdmore.c`'s is `results-more-win98se-86box.txt`.

```
wcl386 -bt=nt -l=nt_win -fe=CDWIN.EXE cdwin.c
wcl -ml cddos.c -fe=CDDOS.EXE
rust-dos-lock shared --name guest-probe-cd-change -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --cd a.iso --put 'CDWIN.EXE=C:\CDWIN.EXE' --run 'C:\CDWIN.EXE D:' \
    --log 'C:\CDWIN.TXT' --done done --timeout 900 \
    --out results-win98se-86box.txt
```

## What it shows

On Windows 98 SE:

- An open file stays open when its disc goes out. Once the disc is back,
  every seek and read succeeds, of bytes never read before too. It makes
  no difference whether another disc was in meanwhile, or whether a file
  was opened by name in between.
- While another disc is in, a read of bytes that Windows read before can
  succeed from its cache, as in `cdwin.c`, or stop the machine, as in
  `cdmore.c`, with a full screen: "Error Reading CD-ROM in Drive D: Please
  Insert CD-ROM DISC_C With Serial Number 3295-6288 in Drive D:". Reads of
  other bytes stop it in `cdwin.c`, whose screen names DISC_A and
  3091-5C86. SEM_FAILCRITICALERRORS is set in both. What the read returns
  after an answer there isn't in the logs.
- With the drive empty, a read of bytes that were read before succeeded,
  and opening a file by its name failed with error 21. Other reads weren't
  tried.
- With `a2.iso` in, the open files read that disc's bytes. Its label and
  serial number are those of disc A, and so is its whole volume
  descriptor.
- The attributes of a file are 1, of a hidden one 3 and of a folder 10h,
  from GetFileAttributes, GetFileAttributesEx and FindFirstFile.
- GetFileInformationByHandle and MSVCRT's `_fstat` give a file's own
  attributes, serial number and index with its disc in, with another disc
  in and with none.
- Sharing isn't checked on a CD. `BOTH.DAT`, open with no sharing, opens
  again by its name with every access and share mode that opens it when it
  isn't open, on the same disc and with disc B in, and gives the bytes of
  the disc that is in. GetPrivateProfileString reads an INI file that is
  open so. GENERIC_WRITE alone always fails with error 5, and with
  GENERIC_READ it succeeds.
- MoveFile on the CD and DeleteFile fail with error 5, whether the file is
  open or not. The later CopyFile calls fail because the first one made a
  read-only `C:\CDCOPY.DAT`.

In DOS with MSCDEX:

- An open file stays open, and reads the sectors where it was on its own
  disc from whichever disc is in: with disc B in, `ONE.DAT` gives bytes of
  `TWO.DAT`. With its disc back it reads as before, apart from one read
  right after the first change back that still got disc B's bytes. That may
  be a cache, which wasn't tested.
- With no disc in, a read is a critical error (INT 24h, code 0Bh). The
  handler fails it, and the read gives 0 bytes.

## rust-dos

Files open on a CD image stay open when another image goes in, by whatever
way, and when the drive is unmounted. They read their own disc the whole
time, so a program that reads with the right disc in gets what it gets on
Windows. With another disc or none in, rust-dos departs from both systems
on purpose. Windows asks for the disc, DOS reads the wrong disc's sectors
or fails with a critical error, and a disc with the same label and serial
number passes for the first one. rust-dos reads on from the file's own
image: a player who changed the disc too early or too late loses nothing
by it, and an installation doesn't get another disc's bytes.
`files_open_on_a_cd_image_outlive_a_change_of_the_disc` in
`src/disk/tests.rs` checks it.

The attributes, sharing and errors of a CD's files are as above, for an
image and for a folder mounted as a CD, and a file on an image keeps its
disc's serial number (`fixtures/probe-cd-volume` says what that is). Two
things differ. The index is one of rust-dos's own, and so is the serial
number of a folder. And rust-dos has no empty CD drive: an unmounted one is
no drive, so opening a file there fails with the error of a drive that
isn't there.
