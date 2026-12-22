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

- **The last error** never changes: the result is the error.
- **The lists** (RasEnumConnections, RasEnumEntries, RasEnumDevices) are
  empty: 0, with the bytes and the count set to 0. With 0 bytes given the
  buffer isn't looked at. Else a NULL buffer or a wrong dwSize gives 610,
  or 1784 from RasEnumDevices, and leaves both as they were. A phone
  book's name isn't looked at.
- **The sizes taken** are 32 and 412 for RASCONN, 28 and 264 for
  RASENTRYNAME, 152 for RASDEVINFO, 60, 64 and 160 for RASCONNSTATUS, and
  1052 for RASDIALPARAMS, 736 too in RasDial.
- **A connection's handle** is never one: 6 from RasHangUp,
  RasGetConnectStatus and RasGetProjectionInfo, after 610 for a NULL
  pointer and, from RasGetConnectStatus alone, 632 for a wrong dwSize.
- **RasDial**, and the calls that read or set an entry's parameters, find
  no entry (623). RasDial sets the connection to 0 first.
- **RasGetErrorString** has a text for 600 to 750. Any other number, and a
  buffer of 0 or 1 bytes, gives 87.
- **An entry's name** has up to 256 characters, not all of them spaces,
  and no tab or `\/:*?"<>|`: else 123. RasDeleteEntry gives 123 for a good
  name too, and RasRenameEntry 621.
- **The Unicode functions** give 120. Those of the newer functions
  (RasValidateEntryName, RasRenameEntry, RasDeleteEntry, RasEnumDevices)
  aren't there.

A pointer to address 1, "bad" in the log, faulted in some of the lines of
one run and could be read in another, so those lines say little. rust-dos
gives RasGetErrorString's texts in its own words.

Not in rust-dos: RasGetEntryProperties and RasSetEntryProperties,
RasGetCountryInfo, RasConnectionNotification, the dialogs that make and
edit entries, and the functions whose names start with Rna. The log has
RasGetEntryProperties's errors. Windows 95 wasn't measured, nor a machine
with a modem, an entry or a connection.

The test `win32_rasapi32_tests` replays the log.

## Running it

Build with `build.sh` (MinGW-w64), then run it in a new empty folder.
`$root` is the checkout, `$image` a Windows 98 SE image and `$box` 86Box's
executable. The paths have to be absolute.

```sh
rust-dos-lock shared --name rasoff -- python "$root/tools/guest_probe.py" \
  --kind windows --image "$image" --86box "$box" \
  --put "$PWD/rasoff.exe=C:\\RASOFF.EXE" --run 'C:\RASOFF.EXE' \
  --log 'C:\RAS.TXT' --done done --work "$PWD/work" --out "$PWD/results.txt"
```
