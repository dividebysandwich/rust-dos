# Profile writes that change nothing, or can't

What Windows 98 SE's `WritePrivateProfileStringA`,
`WritePrivateProfileSectionA`, `WritePrivateProfileStructA`,
`WriteProfileStringA` and the 16-bit KERNEL's two string writes do when
the key has the value already, when the file is read-only, open elsewhere
or on a CD, and when its text has `\n` line ends, a zero byte or a 1Ah.

## The probe

`prfsame.c` makes a file for each case, writes once, empties Windows'
memory of the last profile with a call without names, and logs the
result, the last error (777 before the call) and the file's bytes.
`prfsam16.c` makes the 16-bit calls. `sh build.sh` builds `PRFSAME.EXE`
with MinGW, without the C library, and `build16.cmd` builds
`PRFSAM16.EXE` with Open Watcom. `run.bat` runs both and joins their logs
(it needs CRLF line ends in the guest).

D: is a CD with two files: `TIDY.INI`, with the lines `[s]`, `k=1` and
`l=2`, and `SPACES.INI`, with `[s]`, `k = 1 ` and `l=2`, each with a CRLF
behind every line.

```sh
python tools/guest_probe.py --kind windows --image W98SE.img \
    --cd PRFSAME.ISO --put 'RUN.BAT=C:\SAME.BAT' \
    --put 'PRFSAME.EXE=C:\PRFSAME\PRFSAME.EXE' \
    --put 'PRFSAM16.EXE=C:\PRFSAME\PRFSAM16.EXE' --run 'C:\SAME.BAT' \
    --log 'C:\SAME.TXT' --done 'all done' --out results-win98se-86box.txt
```

`results-win98se-86box.txt` is Windows 98 SE's log in 86Box.

## Results

- **The file is opened first,** to read and write and shared for
  reading, whatever the write would change. So the value that the key has
  already, the lines that the section has already and the removal of a key
  that isn't there fail too: with error 5 if the file is read-only, and
  with error 32 if another handle of it can write, or doesn't share
  reading and writing. With a handle that only reads and shares both, the
  write succeeds.
- **On a CD** a write to a file that is there succeeds, leaves the last
  error alone and changes nothing. One to a missing file fails with
  error 5.
- **The value that the key has already** is compared with the text behind
  the `=` and the spaces after it, up to the line's end. If they are
  equal, the file stays as it is, with the spaces before the key, around
  the `=` and in other lines. Quotes around the old value or spaces behind
  it make a difference: then the file is written, and with it the other
  lines lose their spaces as with any write.
- **A section's lines** are written also when they are the same. If
  another section follows, one empty line stands before it afterwards,
  whether there was none or several.
- **A zero byte** ends the text that Windows reads. A write keeps it and
  everything behind it. A new section goes behind all of that, where
  Windows doesn't read it.
- **A 1Ah at the file's end** goes with the first write that changes
  something. One within a line stays.
- **`\n` line ends** break the file: any write of a key that is there,
  also of its own value, removes the lines behind the key.
- **The 16-bit calls and WriteProfileStringA** do the same as
  WritePrivateProfileStringA, as far as the probe asks them.

## Where rust-dos differs

- A file with `\n` line ends keeps its lines, and isn't written for the
  value that the key has already.
- A new section goes before the zero byte, so that it is found again.
- WritePrivateProfileSection without lines, for a section without lines
  that another follows directly, puts an empty line between them. Windows
  damages the next section's name there (`[ [ b ]` in the log).
