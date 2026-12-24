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

## The runs

Windows 98 SE, and its DOS mode with MSCDEX, ran in 86Box 6.0 on the
standard machine of [guest-probes.md](../../docs/guest-probes.md) with an
ATAPI CD-ROM drive. The discs were changed through 86Box's Media menu,
"Eject" and then the image. The logs are `results-win98se-86box.txt` and
`results-dos-mscdex-86box.txt`, with CRLF turned into LF.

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
- While another disc is in, a seek and a read of bytes that Windows has in
  its cache succeed. A read of others stops the machine with a full
  screen, "Please Insert CD-ROM DISC_A With Serial Number 3091-5C86 in
  Drive D:", also with SEM_FAILCRITICALERRORS set. The Windows log ends
  there. The Windows probe has no step that reads with the drive empty;
  the DOS one has.
- Windows knows the disc by its label and serial number, which it makes
  from the volume descriptor: with `a2.iso` in, the open files read that
  disc's bytes.

In DOS with MSCDEX:

- An open file stays open, and reads the sectors where it was on its own
  disc from whichever disc is in: with disc B in, `ONE.DAT` gives bytes of
  `TWO.DAT`. With its disc back it reads as before, apart from one read
  right after the first change back that still got disc B's bytes, from a
  cache.
- With no disc in, a read is a critical error (INT 24h, code 0Bh). The
  handler fails it, and the read gives 0 bytes.

## rust-dos

Files open on a CD image stay open when another image goes in, by whatever
way, and when the drive is unmounted. They read their own disc the whole
time. That is the same as the real system whenever a program reads with the
right disc in. It differs when another is in: Windows asks for the disc
and DOS reads the wrong one's sectors, where rust-dos reads on.
`files_open_on_a_cd_image_outlive_a_change_of_the_disc` in
`src/disk/tests.rs` checks it.
