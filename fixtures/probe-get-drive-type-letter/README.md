# What GetDriveTypeA answers for a drive letter and a colon

Final Fantasy VIII and its FF8Config look for the game's CD by calling
GetDriveTypeA on "c:", "d:" and on (a letter and a colon, with no
backslash) until one answers DRIVE_CDROM. rust-dos answered
DRIVE_NO_ROOT_DIR for every such string, so both programs looped for
ever.

`gdtlet.c` is a Windows program. It calls GetDriveTypeA on "A:", "C:",
"c:", "D:", "d:", "E:", "Z:", "C:\", "D:\", "D:." and "C:.", and on the
relative forms ".", ".\", "..", "C:..", "C:.\", "C:./", "C:\.",
"C:\PRB\.." and "D:..", with the current directory set to C:\PRB, C:\,
D:\, a folder of the CD (D:\DXSETUP), C:\WINDOWS, D:\DXSETUP again and
C:\ in turn. It sets the last error to 1234 before each call, and logs
the string, the answer and the last error, and what GetFullPathNameA
makes of "C:" and "D:" at each step. `build.cmd` builds it.

`gdtdeep.c` asks about the rest: relative paths from a folder two
levels deep (C:\WINDOWS\SYSTEM), doubled separators inside a path
("C:\WINDOWS\\..", "C:\WINDOWS\..\\", "..\\"), ".." after a folder
that isn't there ("C:\NOSUCH\.."), from C:\WINDOWS\SYSTEM, C:\PRB and
C:\. For each string it logs GetFullPathNameA's answer and what
GetDriveTypeA, GetDiskFreeSpaceA and GetVolumeInformationA give, with
their last errors. Last, it logs where SetCurrentDirectoryA("D:") goes
after D:\DXSETUP and then C:\WINDOWS. `build.cmd` builds it too.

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

`gdtdeep.exe` ran the same way, with Final Fantasy VIII's first disc
(which has a DXSETUP folder) as the CD: `results-gdtdeep-win98se-86box.txt`.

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
- **The path is resolved first, as GetFullPathNameA resolves it, and
  names a root when nothing is left after the drive.** From C:\PRB,
  "C:..", "..", "C:\." and "C:\PRB\.." are DRIVE_FIXED with
  ERROR_FILE_NOT_FOUND, and ".", ".\", "C:.\" and "C:./" are
  DRIVE_NO_ROOT_DIR; from C:\ all of them are DRIVE_FIXED; from D:\ the
  relative ones without a drive (".", ".\", "..") are DRIVE_CDROM, and
  from D:\DXSETUP "." is DRIVE_NO_ROOT_DIR and ".." DRIVE_CDROM. "D:.."
  is DRIVE_CDROM from everywhere.
- **A drive other than the current one counts from its root**, as if a
  Win32 process on Windows 98 kept one current directory: with D:\DXSETUP
  current, GetFullPathNameA("C:") is "C:\" and "C:" is DRIVE_FIXED; with
  C:\PRB or C:\WINDOWS current, GetFullPathNameA("D:") is "D:\", also
  right after D:\DXSETUP, and "D:" is DRIVE_CDROM.
- **Case doesn't matter:** "c:" and "d:" answer as "C:" and "D:".
- **Drives that aren't there** ("E:", "Z:") are DRIVE_NO_ROOT_DIR.
- **".." takes off one level**, and stops at the root: from
  C:\WINDOWS\SYSTEM, ".." and "C:.." are C:\WINDOWS (DRIVE_NO_ROOT_DIR),
  and "..\.." and "..\..\.." the root (DRIVE_FIXED).
- **An empty name inside a path is a level that names no folder.**
  ".." takes it off: "C:\WINDOWS\\.." is C:\WINDOWS, and
  "C:\WINDOWS\..\\" is the root, DRIVE_FIXED, as is "..\\" from C:\PRB.
  Two separators at the start ("C:\\\") name no root. rust-dos's
  GetFullPathNameA drops empty names, and gives "C:\" for both
  "C:\WINDOWS\\.." and "C:\\\" (#4092). The probe asked
  only about an empty name just before ".." or at the end. That it is a
  level anywhere else, before a real name or several in a row, is what
  rust-dos assumes, not what the probe shows.
- **A folder that isn't there counts** as one that is: "C:\NOSUCH\.."
  is the root.
- **GetDiskFreeSpaceA and GetVolumeInformationA name a root as
  GetDriveTypeA does**, for the strings `gdtdeep.c` asks about, all
  from folders on C:. Each succeeds for every one GetDriveTypeA answers
  with the drive's kind, and fails for the others, which name a folder
  or start with two separators: GetDiskFreeSpaceA with
  ERROR_INVALID_NAME (123), GetVolumeInformationA with
  ERROR_BAD_PATHNAME (161). On success GetDiskFreeSpaceA leaves the last
  error, and GetVolumeInformationA, given a label buffer and the serial,
  length and flags pointers but no file system buffer, sets
  ERROR_FILE_NOT_FOUND for the hard disk, as GetDriveTypeA does. No
  probe asked these two calls about "", "1:", files, drives that aren't
  there or the floppy drive.
- **SetCurrentDirectoryA("D:")** after D:\DXSETUP and then C:\WINDOWS
  goes to D:\, the root (#4092). The probe doesn't log whether the step
  into D:\DXSETUP worked, so this doesn't show that D: kept no folder
  of its own.
