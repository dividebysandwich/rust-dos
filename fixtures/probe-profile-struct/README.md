# Structures in profiles

What Windows 98 SE's `WritePrivateProfileStructA` and
`GetPrivateProfileStructA` do. Vampire: The Masquerade - Redemption
calls them at its start.

## The probe

`prfstr.c` writes structures, reads them back, and reads values that no
write makes. `sh build.sh` builds `PRFSTR.EXE` with MinGW, without the
C library. It logs to `C:\PRFSTR\OUT.TXT`. Its last call reads into a
NULL buffer, which ends the program with a page fault, so the log has
no "done" line. `tools/guest_probe.py` runs it:

```sh
python tools/guest_probe.py --kind windows --image W98SE.img \
    --put 'PRFSTR.EXE=C:\PRB\PRFSTR.EXE' --run 'C:\PRB\PRFSTR.EXE' \
    --log 'C:\PRFSTR\OUT.TXT' --settle 45 --out results-win98se-86box.txt
```

`results-win98se-86box.txt` is Windows 98 SE's log in 86Box.

## Results

- **The value** is two upper-case hexadecimal digits a byte, and then
  two of the low byte of the bytes' sum. A structure of 0 bytes is `00`.
- **No structure** (NULL) removes the key when the size is 0, and fails
  with any other size. With no key the section goes, whatever the
  structure. With no section the call fails.
- **A read** wants a value of exactly the asked size. Then it writes the
  bytes, and only after that checks the sum: with a wrong one the call
  fails and the bytes are in the buffer. With another size nothing is
  written.
- **Digits** may be lower case. A character that isn't one doesn't make
  the call fail by itself: it counts as its code without bit 5, less
  0x37, so `G` is 16 and `:` 0xE3, and the sum decides. Quotes around
  the value don't count.
- **The last error** isn't set when a call fails for one of these
  reasons. When the file can't be opened it is 2 or 3, also after a
  write that then makes the file and succeeds.
- **No file name**, NULL or empty, is WIN.INI.
- **The W calls** fail with error 120 (not implemented).
- **Constants:** with the names passed as constants, in read-only
  memory, the probe ended with a page fault, so it passes copies. Why
  Windows 98 writes there wasn't looked into. rust-dos accepts such
  names.
