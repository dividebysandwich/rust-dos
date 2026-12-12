# The aliases Windows 98 SE gives long names

What VFAT on Windows 98 SE names a file whose long name needs an 8.3
alias, which rust-dos gives the entries of host folders
(`disk::short_names`). `alias.c` makes the files of four folders and
writes what GetShortPathNameA says each one's alias is. rust-dos numbers
a host folder's names in their sorted order, so names that share a
start and an extension are made in that order. Only files are made, and
no number goes past 2.

`build.sh` builds `ALIAS.EXE`. Run from the repository's root:

```sh
CC=i686-w64-mingw32-gcc-win32 sh fixtures/probe-host-aliases/build.sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-host-aliases/ALIAS.EXE=C:\PRB\ALIAS.EXE' \
    --run 'C:\PRB\ALIAS.EXE' --log 'C:\PRB\ALIAS.TXT' --done done \
    --work WORK --out results-win98se-86box.txt
```

## Results

`results-win98se-86box.txt`, on the Windows 98 SE image of
`tools/guest_probe.py` in 86Box: a long name gets the first `~N` whose
whole 8.3 name, extension included, no other entry has. So the number
counts per start of the name and extension together:

- "Day Of The Tentacle.BIN" and "Day Of The Tentacle.cue" are
  DAYOFT~1.BIN and DAYOFT~1.CUE.
- Demise's "DemiseAnim.ocx", made after "DEMISE Internet
  Server.exe", is DEMISE~1.OCX, and "DemiseSec.dll", after
  "DemiseBmp.dll", DEMISE~2.DLL.
- "Abcdef c.txt", after "Abcdef a.dat" and "Abcdef b.txt", is
  ABCDEF~2.TXT.
- ".gitignore" is GITIGN~1 beside "gitignore old.txt" (GITIGN~1.TXT).

rust-dos before it took this rule counted `~N` per start of the name
whatever the extension, as it took DOSBox to, which gives DAYOFT~2.CUE
and DEMISE~2.OCX for these.
