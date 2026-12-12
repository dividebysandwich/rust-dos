# What GetDriveTypeA answers for a drive letter and a colon

Final Fantasy VIII and its FF8Config look for the game's CD by calling
GetDriveTypeA on "c:", "d:" and on (a letter and a colon, with no
backslash) until one answers DRIVE_CDROM. rust-dos answered
DRIVE_NO_ROOT_DIR for every such string, so both programs looped for
ever.

`gdtlet.c` is a Windows program. It calls GetDriveTypeA on "A:", "C:",
"c:", "D:", "d:", "E:", "Z:", "C:\", "D:\", "D:." and "C:.", with the
current directory set to C:\PRB, C:\, D:\, a folder of the CD
(D:\DXSETUP) and C:\WINDOWS in turn. It sets the last error to 1234
before each call, and logs the string, the answer and the last error.
`build.cmd` builds it.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on the standard
machine of `tools/guest_probe.py`, with a CD that has a DXSETUP folder
in an ATAPI drive on the secondary IDE channel:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put gdtlet.exe='C:\PRB\GDTLET.EXE' --run 'C:\PRB\GDTLET.EXE' \
    --log 'C:\PRB\GDTLET.TXT' --done done \
    --set 'Floppy and CD-ROM drives.cdrom_01_ide_channel=1:0' \
    --set 'Floppy and CD-ROM drives.cdrom_01_parameters=8, atapi' \
    --set 'Floppy and CD-ROM drives.cdrom_01_image_path=DISC.cue' \
    --out results-win98se-86box.txt
```

The machine has a floppy drive (A:), its hard disk (C:) and the CD drive
(D:), and no other drive.

## Results

- **"X:" and "X:." name the drive's current directory.** When that is
  the root, the answer is the drive's kind, with the same last error as
  "X:\": "C:" is DRIVE_FIXED (3) with ERROR_FILE_NOT_FOUND, "D:" is
  DRIVE_CDROM (5), "A:" is DRIVE_REMOVABLE (2). When the current
  directory is a folder (C:\PRB, C:\WINDOWS, D:\DXSETUP), the current
  drive's "X:" and "X:." are DRIVE_NO_ROOT_DIR (1), the last error
  untouched.
- **Only the current drive's folder counts.** With C:\PRB or C:\WINDOWS
  current, "D:" is DRIVE_CDROM; with D:\DXSETUP current, "C:" is
  DRIVE_FIXED. After D:\DXSETUP and then C:\WINDOWS, "D:" is DRIVE_CDROM
  again.
- **Case doesn't matter:** "c:" and "d:" answer as "C:" and "D:".
- **Drives that aren't there** ("E:", "Z:") are DRIVE_NO_ROOT_DIR.
