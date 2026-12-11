# Win16 SizeofResource for a resource past the end of the file

This probe is for #3889. Mordor: The Depths of Dejenol 1.1's setup
stopped with "Out of memory" from its unzipper, UNWIP.EXE. Its last
resource has a length in the NE resource table, in 512-byte units,
that runs 58 bytes past the end of the file, and rust-dos's
SizeofResource answered 0 for it.

`resprb.c` is a 16-bit Windows program with one RCDATA resource of
1000 bytes (`data.bin`, from `make_data.py`), last in its file.
`build.sh` builds it with Open Watcom (`WATCOM` set to its folder) as
`RESFULL.EXE`, and `cut.py` makes two copies of it: `RESLONG.EXE`,
whose resource table gives the resource 1058 bytes, 58 past the end of
the file, and `RESCUT.EXE`, which ends 100 bytes before the
resource's end. Each logs to `RESPRB.TXT` in its folder what
FindResource, SizeofResource, LoadResource (and GlobalSize and
LockResource of its block) and AccessResource with `_lread` of
SizeofResource's bytes give for the resource. `RESFULL.EXE` starts
`RESLONG.EXE`, which starts `RESCUT.EXE`, which writes `done`.

## The runs

`tools/guest_probe.py` ran them on Windows 98 SE in 86Box and on
rust-dos's built-in Windows 98 SE:

    python tools/guest_probe.py --kind windows --image W98SE.IMG \
        --put RESFULL.EXE='C:\PRB\RESFULL.EXE' \
        --put RESLONG.EXE='C:\PRB\RESLONG.EXE' \
        --put RESCUT.EXE='C:\PRB\RESCUT.EXE' \
        --run 'C:\PRB\RESFULL.EXE' --log 'C:\PRB\RESPRB.TXT' \
        --done done --out results-win98se-86box.txt \
        --rust-dos RUST-DOS.EXE --rust-dos-out results-rust-dos-main.txt

`results-win98se-86box.txt` is Windows'. `results-rust-dos-main.txt`
is rust-dos at main 454e07f63 with #3884, which doesn't touch Win16
resources. The pull request's build has no run here yet:
`results-rust-dos-branch.txt` goes beside them once it has.

## Results

- **SizeofResource gives the table's length** (1058 for `RESLONG.EXE`,
  1000 for `RESCUT.EXE`), even though the file has fewer bytes of the
  resource. Main gave 0 for both.
- **LoadResource fails** (0) for both, and **`_lread` from
  AccessResource reads what the file has** (1000 and 900 bytes). Main
  did both already, though its `_lread` read 0 bytes, as it was asked
  for SizeofResource's 0.
- A resource that is whole (`RESFULL.EXE`) gives the same on both.
