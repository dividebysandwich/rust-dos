# GetPrinterA and SetPrinterA on Windows 98 SE

Deer Hunter 2 prints its trophy room in landscape: it gets the default
printer's PRINTER_INFO_2 with `GetPrinterA`, changes its DEVMODE, sets it
with `SetPrinterA`, makes a DC of the printer without a DEVMODE, and sets
the old one again. This probe shows what the two functions do for that,
and what they answer to other levels, sizes, commands and handles.

`setprn.c` writes `C:\PRB\SETPRN.TXT` and ends it with `done`. It
installs Windows' own HP LaserJet Series II driver on `LPT1:` as "Probe
printer", and logs:

- `GetPrinterA` at levels 0 to 9 without a buffer and with a big one, at
  level 2 with buffers too small by some and by one byte, without
  `needed`, and with handles that aren't a printer's. The last error is
  4242 before each call. A call that faults inside WINSPOOL is logged with
  the fault's address and the result -1;
- `EnumPrintersA` at levels 1, 2 and 5 beside `GetPrinterA`'s;
- `SetPrinterA` at level 2 with the change Deer Hunter 2 makes, with an
  orientation without its bit in `dmFields`, without a DEVMODE, without
  the driver's part of it, and with a comment and a location. After each,
  the messages a window got, the DEVMODE that `GetPrinterA`,
  `EnumPrintersA` and `DocumentPropertiesA` give, the size of a new DC,
  and after some the values of the printer's registry key;
- `SetPrinterA` at the other levels, and the commands of level 0.

With `-DMORE` it logs instead:

- what a DC, ResetDC, `DocumentPropertiesA` with an input and the Print
  dialog do with a DEVMODE whose `dmFields` name the orientation or don't,
  while the printer's own is landscape or portrait;
- `SetPrinterA` with an orientation without its field, with copies, with a
  `dmSize` of 0, 40, 46, 66 and 148, and with a null comment and location
  after others;
- the status after each command, while the printer is paused.

Build it with MinGW-w64 (`i686-w64-mingw32-gcc -O1 -mwindows -o
setprn.exe setprn.c -lwinspool -lcomdlg32`) and run it with `tools/guest_probe.py`
(`docs/guest-probes.md`) as `C:\PRB\SETPRN.EXE`. Put `HPPCL.DRV`,
`UNIDRV.DLL`, `UNIDRV.HLP`, `ICONLIB.DLL`, `FINSTALL.DLL` and
`FINSTALL.HLP` in `C:\WINDOWS\SYSTEM` first. They are in the cabinets of
the Windows 98 SE CD and aren't part of this folder.

`results-win98se-86box.txt` and `results-more-win98se-86box.txt` are its
logs on an English Windows 98 SE in 86Box 6.0:

- Windows 98 SE has PRINTER_INFO_1, 2 and 5. Strings that are empty are
  null pointers. PRINTER_INFO_1's description is the printer's name, its
  driver's and its location, with commas between them.
- A buffer that is too small fails with 122 and gives the size needed. A
  success sets the last error to 0. A handle that isn't a printer's fails
  with 6, whatever the level.
- Levels 3 and 4 fail with 50. Levels 0 and 6 to 9 answer TRUE with 0
  bytes needed when there is no buffer, and fault when there is one.
- `SetPrinterA`'s DEVMODE becomes the printer's at once, for other handles
  too: `Default DevMode` in its registry key. A DC made without a DEVMODE
  has its orientation. A null DEVMODE leaves the printer's as it is. No
  window gets a message.
- The comment and the location go into `Description` and `Location`.
  Clearing the attribute of the default printer changes nothing.
- `SetPrinterA` fails with 124 at levels 1, 3, 4 and 6 to 9, with 87 for a
  null PRINTER_INFO_2 or an unknown command, and with 1803 for command 0
  at level 0. Pausing shows as status 1.
- All four calls take the printer's own orientation when the DEVMODE's
  `dmFields` don't name one. The printer's own counts without its field.
- A DEVMODE with a `dmSize` of 0 leaves the printer's settings as they were
  and garbles its device name. One of 40 to 66 bytes gives the printer the
  driver's defaults, whatever it asks for:
  `results-short-landscape-win98se-86box.txt`, the log of an earlier version
  of this part, has such DEVMODEs ask for landscape.
  Of one of 148 bytes without the driver's own part, the fields that
  `dmFields` names go into the defaults: an unnamed number of copies is 1.
- A null comment or location clears the one that was there.
- A paused printer stays paused after a purge and after a status is set,
  which goes on top. Setting the status 1 doesn't pause it, and the other
  bits outlast a pause, a resume and a purge. The registry key's `Status`
  has the pause alone.

What the built-in one does differently:

- Where Windows 98 SE faults in `GetPrinterA`, it answers TRUE and leaves
  the buffer alone, or fails with 122 for a null buffer with a size.
- `GetPrinterA` never gives a DEVMODE that was too short back, and the device
  name stays.
- It takes a DEVMODE of 148 bytes whole, whatever its `dmFields` name, as
  its own has no driver's part that would tell them apart.
- The registry key's `Status` has the bits that a program set too.
- The strings and the DEVMODE follow the structure in the buffer. Windows
  98 SE puts them at the buffer's end.
- Its printer prints on the paper and at the resolution that
  `[printer]` names, so a DEVMODE's paper and dots an inch aren't kept,
  while a quality such as DMRES_LOW is kept and changes nothing.
- Its DEVMODE has no part of the driver's own, and its `dmFields` name
  neither copies nor duplex nor collation: the printer prints one copy.
- `SetPrinterA` looks at the DEVMODE, the comment and the location alone.
  The other members of PRINTER_INFO_2 and 5, such as the priority, the
  attributes and the share name, stay as they were.
- It holds no jobs, so the pages of a paused printer still go out.
