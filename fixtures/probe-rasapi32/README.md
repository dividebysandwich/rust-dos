# RASAPI32 on Windows 98 SE with nothing to dial

What RASAPI32's functions answer on Windows 98 SE with Dial-Up Networking
installed, no modem, no phone-book entry and no open connection. A game's
Internet library asks RASAPI32 whether a connection is open. Dominant
Species (1998) links it for that, and didn't start without the DLL.

`results-win98se.txt` is `rasoff.c`'s log from Windows 98 SE in 86Box.
Before each call the buffer is filled with CCh, the last error is set to
1234h (4660) and the count to 77h. `cb` is the byte count's value after the
call, `size` the first dword of the buffer, and `changed` how many bytes of
the buffer after it the call wrote.

`results-more-win98se.txt` is `rasmore.c`'s, from the same system. "no
buffer" and the like are pointers to memory that is reserved and never
there, FA017h (1024023) stands for a call that faulted, and `device cb` is
the byte count of a device's data. It starts with the DLLs that RASAPI32
imports, which `src/win32/system_imports.rs` has.

`results-rest-win98se.txt` is `rasrest.c`'s, from the same system, and has
its version: build 2222 A, RASAPI32.DLL 4.10.0.2222. "read-only" is a page
that can be read and not written, and "over the edge" a structure whose
last bytes aren't there.

- **The last error** doesn't change in a call that returns: the result is
  the error. There are two exceptions. RasDial leaves 6 when it finds no
  entry, and the first RasEnumDevices that succeeds leaves 0, whatever
  bytes it was given. Each log is from a fresh boot, so it doesn't show
  whether that is the first of a process. rust-dos doesn't do it (#5090).
- **The lists** (RasEnumConnections, RasEnumEntries, RasEnumDevices) are
  empty: 0, with the bytes and the count set to 0. With 0 bytes given the
  buffer isn't looked at. Else a NULL buffer or a wrong dwSize gives 610,
  or 1784 from RasEnumDevices, and leaves both as they were. Any byte
  count but 0 will do, and a phone book's name isn't looked at. For a byte
  count or a count that can't be written, RasEnumDevices gives 87, and for
  such a buffer 1784. The others fault for memory that isn't there.
- **The sizes taken** are 32 and 412 for RASCONN, 28 and 264 for
  RASENTRYNAME, 152 for RASDEVINFO, 60, 64 and 160 for RASCONNSTATUS, and
  1052 for RASDIALPARAMS, 736 too in RasDial.
- **A connection's handle** is never one: 6 from RasHangUp,
  RasGetConnectStatus and RasGetProjectionInfo, after 610 for a NULL
  pointer and, from RasGetConnectStatus alone, 632 for a wrong dwSize.
  RasGetConnectStatus faults for a buffer that can't be read, and
  RasGetProjectionInfo for a byte count that can't.
- **RasGetEntryProperties** knows no entry (87), and for a NULL or empty
  name gives what a new one starts with. It gives 603 with the size, 1768,
  if the bytes are fewer, then 1784 for a buffer without that dwSize, then
  87 for a device's data with a size and no buffer. A byte count that can't
  be written gives 87, an entry or a device's buffer that can't be written
  to its last byte 1784, and the device's byte count faults. The new entry
  has the options 2100h, the protocols 7 and the framing 1.
- **RasDial**, and the calls that read or set an entry's parameters, find
  no entry (623), and fault for parameters that can't be read. RasDial sets
  the connection to 0 first, and gave 610 for parameters in read-only
  memory that held only their size. Neither the extensions, a phone book's
  name nor the notifier changes its answer, and no function or window is
  notified in the 2 seconds after.
- **RasGetErrorString** has a text for 600 to 750. Any other number, and a
  buffer of 0 or 1 bytes, gives 87. 751 to 756 leave an empty string, and
  the numbers after them leave the buffer alone.
- **An entry's name** has up to 256 characters, not all of them spaces,
  and none of 01h to 1Fh and `\/:*?"<>|`: else 123. RasDeleteEntry gives
  123 for a good name too, and RasRenameEntry 621. Of the old name
  RasRenameEntry checks the length alone.
- **The functions without the A** (RasEnumDevices and the like) are the A
  functions, at the same addresses.
- **The Unicode functions** give 120. Those of the newer functions
  (RasValidateEntryName, RasRenameEntry, RasDeleteEntry, RasEnumDevices)
  aren't there.

A pointer to address 1, "bad" in the first log, faulted in some of the
lines of one run and could be read in another, so those lines say little.
rust-dos gives RasGetErrorString's texts in its own words.

Not in rust-dos, so GetProcAddress doesn't find them:
RasSetEntryProperties, RasGetCountryInfo, RasCreatePhonebookEntry,
RasEditPhonebookEntry, RasConnectionNotification, DialEngineRequest,
DialInMessage, RasDial16, ClAdvDevDlgProc, and the functions whose names
start with Rna or Suprv. #5090 lists them and the calls that weren't
tried. A machine with a modem, an entry or a connection wasn't measured.
Nor were Windows 95 and Windows 98's first edition: with
`windows_version=95` and `98`, rust-dos gives the answers of 98 SE.

The test `win32_rasapi32_tests` makes most of the calls in the three logs
and compares the answers. It leaves out those that fault, and some that
don't, among them the structures over the edge, the window as a notifier,
names with bytes from 80h, most of the wrong sizes and some of the pointers
that can't be read.

## Running it

Build them with `build.sh` (MinGW-w64), then run each in a new empty folder.
`$root` is the checkout, `$image` a Windows 98 SE image and `$box` 86Box's
executable. The paths have to be absolute.

```sh
rust-dos-lock shared --name rasoff -- python "$root/tools/guest_probe.py" \
  --kind windows --image "$image" --86box "$box" \
  --put "$PWD/rasoff.exe=C:\\RASOFF.EXE" --run 'C:\RASOFF.EXE' \
  --log 'C:\RAS.TXT' --done done --work "$PWD/work" --out "$PWD/results.txt"
```
