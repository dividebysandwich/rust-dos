# Structures in profiles

What Windows 98 SE's `WritePrivateProfileStructA` and
`GetPrivateProfileStructA` do. Vampire: The Masquerade - Redemption
calls them at its start.

## The probe

`prfstr.c` writes structures, reads them back, and reads values that no
write makes. It then writes strings and sections too, to files with empty
lines, comments and spaces. `sh build.sh` builds `PRFSTR.EXE` with
MinGW, without the C library. It logs to `C:\PRFSTR\OUT.TXT`. Its last
call reads into a NULL buffer. In some runs that ends the program with a
page fault, before the "done" line. In the logged one it returned 0.
`tools/guest_probe.py` runs it:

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
  key the section goes, whatever the structure and size. But these calls
  can also fail and change nothing if the size isn't 0. How many do
  differs from run to run: here all but the first, in three earlier runs,
  whose logs aren't kept, only a few. rust-dos never fails them. With no
  section the call fails.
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
- **The other lines of the file** keep their place, comments and empty
  lines included, also when a string or a section is written. Spaces
  before a line and around its first `=` go, and those at its end stay.
  - A new key goes after the section's last line that isn't empty. The
    empty lines before a key stay when it is removed, and those at a
    section's end go with the section.
  - A new section goes after the last one with an empty line between, and
    the file's empty lines at its end stay behind it.
  - WritePrivateProfileSection replaces all lines of the section, empty
    ones and comments too. One empty line stands behind them if another
    section follows (`fixtures/probe-profile-same-value`), and none at the
    file's end. It puts a new section at the file's very end after a line
    end and an empty line, whatever is there, with no end after its last
    line.
  - A value that is written takes the old one's quotes and the spaces
    behind it away, also when the key has that value already.
    `fixtures/probe-profile-same-value` has more on that case, and on
    files that can't be written.
  - A last line without an end gets none from the other writes, unless the
    section it is in is removed.
- **Files with other line ends** come out broken: with "\n" alone the first
  write of a key leaves only the lines before it, and with "\r" alone the
  key isn't found. rust-dos keeps their lines and writes "\r\n".
- **No file name**, NULL or empty, is WIN.INI.
- **The W calls** fail with error 120 (not implemented).
