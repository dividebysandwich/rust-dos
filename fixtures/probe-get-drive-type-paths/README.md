# What GetDriveTypeA answers for paths that aren't a drive's root

This probe was for #3379. Heroes Chronicles' CD check asks
GetDriveTypeA about every drive letter, and about its own program's full
path. rust-dos answered DRIVE_RAMDISK (6) for its own Z: and Ultrasound
drives, which a real PC doesn't have, and DRIVE_FIXED for "C:" without
its backslash.

`gdtpath.c` is a Windows program. It calls GetDriveTypeA on roots,
folders, files that are there and that aren't, forward slashes, a
relative path, an empty string, NULL, and the roots of drives that
aren't there. It sets the last error to 1234 before each call, and logs
the string, the answer and the last error. `build.cmd` builds it.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on the standard
machine of `tools/guest_probe.py`, with a CD in an ATAPI drive on the
secondary IDE channel:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put gdtpath.exe='C:\PRB\GDTPATH.EXE' --run 'C:\PRB\GDTPATH.EXE' \
    --log 'C:\PRB\GDTPATH.TXT' --done done \
    --set 'Floppy and CD-ROM drives.cdrom_01_ide_channel=1:0' \
    --set 'Floppy and CD-ROM drives.cdrom_01_parameters=8, atapi' \
    --set 'Floppy and CD-ROM drives.cdrom_01_image_path=DISC.cue' \
    --out results-win98se-86box.txt
```

The machine has a floppy drive (A:), its hard disk (C:) and the CD drive
(D:), and no other drive.

## Results

- **Only a root names a drive:** "C:\", "C:/" and "c:\", and NULL, "\"
  and "/" for the current drive. "C:" alone is DRIVE_NO_ROOT_DIR (1), as
  are "C:\\", a folder, a file (one that is there too, such as the
  probe's own program), "C:WINDOWS" and "\\.\C:".
- **A drive that isn't there is DRIVE_NO_ROOT_DIR:** B:, E:, F:, X: and
  Z:.
- **The last error:** the hard disk's root sets error 2
  (ERROR_FILE_NOT_FOUND), though the answer is DRIVE_FIXED. The roots of
  the floppy and CD drives leave it alone. An empty string sets error
  161 (ERROR_BAD_PATHNAME), and so does a colon after a character that
  isn't a letter: "1:\", "?:\", "@:\", "[:\", "1:" and "1:X". The
  other strings leave it alone, "?", "1", " ", " C:\", "/WINDOWS" and
  "./WINDOWS" among them.
