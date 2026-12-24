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
- **No structure** (NULL) removes the key whatever the size, and with no
  key the section goes, whatever the structure and size. Some of these
  calls with a size other than 0 fail and change nothing: here those with
  1 byte, and with no key also 3 and 16 bytes. In an earlier run of a
  shorter version of the probe one with 4 bytes failed, which succeeds
  here, so the size alone doesn't decide it. rust-dos never fails them.
  With no section the call fails.
- **A read** wants a value of exactly the asked size. Then it writes the
  bytes, and only after that checks the sum: with a wrong one the call
  fails and the bytes are in the buffer. With another size nothing is
  written.
- **Digits** may be lower case. A character that isn't one doesn't make
  the call fail by itself: it counts as its code without bit 5, less
  0x37, of which a byte's second digit gives the low four bits. So `G`
  is 16, `1G` 0x10 and `1:` 0x13, and the sum decides. Quotes around the
  value don't count.
- **The last error** isn't set when a call fails for one of these
  reasons. When Windows opens the file and can't, it is 2 or 3, also
  after a write that then makes the file and succeeds. Windows keeps the
  last profile in memory and doesn't open it again for the next call,
  which rust-dos does, so a file deleted between two calls gives error 2
  here only after a call with no names, which empties that memory
  (`fresh` in the probe).
- **The other lines of the file** stay as they are, comments and empty
  lines included, and a last line without an end gets none. A new key
  goes after the section's last line that isn't empty, and a new section
  after the last one with an empty line between. The empty lines at a
  section's end go with it when it is removed.
- **No file name**, NULL or empty, is WIN.INI.
- **The W calls** fail with error 120 (not implemented).
