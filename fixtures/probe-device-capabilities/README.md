# DeviceCapabilitiesA on Windows 98 SE

Simba's Pride Active Play imports `DeviceCapabilitiesA` and has code that
asks for the printer's resolutions (`DC_ENUMRESOLUTIONS`). Printing a
picture from its paint program didn't call it. This probe shows the form
of each answer.

`devcap.c` writes `C:\PRB\DEVCAP.TXT` and ends it with `done`. It
installs Windows' own HP LaserJet Series II driver on `LPT1:` as "Probe
printer" and asks for the capabilities 0 to 30, each without and with a
buffer: without a DEVMODE, with the printer's, and with a changed one. It
then gives other ports and printers. The last error is 4242 before each
call, and the buffer is filled with EEh.

Build it with MinGW-w64 (`i686-w64-mingw32-gcc -O1 -mwindows -o
devcap.exe devcap.c -lwinspool`). It runs as `C:\PRB\DEVCAP.EXE`, with the
driver's files that `fixtures/probe-set-printer` names in
`C:\WINDOWS\SYSTEM`.

`results-win98se-86box.txt` is its log on an English Windows 98 SE in
86Box 6.0:

- The lists (papers, their sizes, bins, their names, resolutions, paper
  names) give the number of entries, with a buffer or without one. A name
  is written up to its NUL and the rest of its field stays as it was.
- The sizes of papers are in tenths of a millimetre, the width first.
  `DC_MINEXTENT` and `DC_MAXEXTENT` have the width in the low word.
- 0, 14 (`DC_FILEDEPENDENCIES`), 21, 22 and 25 to 30 give -1.
- A DEVMODE that asks for landscape, 150 dots an inch and 3 copies changes
  only `DC_TRUETYPE`, from 3 to 2, of the capabilities 1 to 18.
- The port isn't looked at. Another printer's name, the driver's name, an
  empty one and a null pointer give -1. The last error is never set.

rust-dos answers for its own printer, which has one paper, one bin and one
resolution, prints one copy and has no fonts of its own
(`DC_TRUETYPE` is `DCTT_BITMAP`).
