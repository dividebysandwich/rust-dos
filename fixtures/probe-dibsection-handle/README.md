# A DIB section's dshSection on Windows 95 and 98

This probe was for #2986. Magic: The Gathering makes its card bitmaps
with `CreateDIBSection` in a file mapping, closes the mapping at once,
and after `DeleteObject` closes the `dshSection` that `GetObject` gave
for the bitmap, if it isn't 0. The emulator gave back the mapping's
handle there, which by then belonged to the game's card-art file, so
the game closed that file and crashed soon after. The probe asks
Windows what `GetObject` gives.

`dsprb.c` makes 16 by 16, 24-bit DIB sections three ways and prints
`GetObject`'s `dshSection`, `dsOffset` and `bmBits` for each:

1. with no section;
2. in a 64 KB mapping of the paging file, at offset 256, with the
   mapping open;
3. in such a mapping at offset 0, with the mapping closed after
   `CreateDIBSection`, as the game does. It then opens its own EXE,
   which can take the mapping's old handle, deletes the bitmap, closes
   `dshSection` if it isn't 0, and reads the file through the handle it
   opened.

It writes the lines to `DSPRB.TXT` in the current folder, or in `C:\`
if it can't, and shows them in a message box.

`DSPRB.EXE` was built with `build.sh` (MinGW-w64's i686 compiler, 10.3,
in WSL Ubuntu 22.04), without the C library. It ran once on each of
two machines in 86Box 6.0 (an AOpen AX6BC with a Pentium II at 350 MHz
and 128 MB), started from Start > Run:

- `results-win95.txt`: Windows 95 OSR 2.5 (GetVersion C0000004).
- `results-win98se.txt`: Windows 98 Second Edition, build 2222
  (GetVersion C0000A04).

The probe writes CRLF line ends; the files are committed with LF.

## Results

Both systems give the same answers:

- **`dshSection` and `dsOffset` are 0** in all three cases, also for a
  section made in a mapping at offset 256 with the mapping still open.
  `GetObject` returns 84, the size of a DIBSECTION.
- **`bmBits` is the view plus the offset:** with offset 256 it ends in
  100h, with offset 0 in 000h, as `CreateDIBSection` gave it.
- **Handles are reused:** after the mapping's handle is closed, the
  file the probe opens gets the same number (2 on Windows 95, 8 on
  Windows 98 SE). Since `dshSection` is 0, the probe closes nothing
  more, and `SetFilePointer` and `ReadFile` on the file work.
- Closing the mapping's handle right after `CreateDIBSection` succeeds,
  and `GetObject` still describes the bitmap after it. The probe doesn't
  write to the bits.

The emulator now gives 0 for `dshSection` and `dsOffset`, and keeps
the section and the offset only for its own use, to let the view go
when the bitmap is deleted.
