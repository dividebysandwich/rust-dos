# A module whose table of non-resident names is cut short

The NE header gives the size of a module's table of non-resident names.
In BIVBX102.DLL, which Activision's Atari 2600 Action Pack comes with
(#5229), that size leaves out the empty name that ends such a table. This
probe records what Windows 98 SE does with such modules.

## The program

`cut.py` makes ten variants of `nresdll.dll`, which has one function,
NONRES, in the table. Each variant has its table at the end of the file.
Two tables are whole, and one of these has a second name, JUNK. The
header's size cuts six in different places, and in five of them other
bytes follow the cut, with JUNK among them in four. The header puts the
last two past the end of the file: one with a size 40 bytes too large,
and one with an offset 4096 bytes past the end.

JUNK has NONRES's ordinal, so GetProcAddress finds it wherever Windows
reads the name, as the whole table with JUNK shows. Where the size cuts
the last ordinal in two, the byte after the cut is 1 in place of the
ordinal's own 0. If Windows took that byte, the ordinal would be 102h,
which the module doesn't have.

`nresprb.c` loads each variant, looks up NONRES and JUNK, calls NONRES,
and writes the results to `C:\PRB\NRESPRB.TXT`.

`build.sh` builds it all with Open Watcom 2.0 beta (the build of
2026-10-01). The variants go to `C:\PRB` on the guest.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos** on the built-in Windows: main at f240a1ec0
  (`results-rust-dos-main.txt`) and the pull request's branch at
  315e2ae81 (`results-rust-dos-branch.txt`). Both runs are from before
  the two variants past the end of the file were added.

With a `--put` for each of the ten DLLs, as for `WHOLE.DLL`:

```
rust-dos-lock shared --name guest-probe-ne-names -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-ne-names/nresprb.exe='C:\PRB\NRESPRB.EXE' \
    --put fixtures/probe-ne-names/WHOLE.DLL='C:\PRB\WHOLE.DLL' \
    --run 'C:\PRB\NRESPRB.EXE' --log 'C:\PRB\NRESPRB.TXT' --done done \
    --out fixtures/probe-ne-names/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-ne-names/results-rust-dos-branch.txt
```

## What Windows 98 SE does

- Every variant loads.
- The table ends where the header's size says. JUNK is found inside the
  table and not after it.
- A last ordinal without its high byte still works, with 0 for that
  byte and not the 1 that follows in the file.
- A last name that is cut, or that has no byte of its ordinal, isn't
  found.
- Where the table runs past the end of the file, no name is found, not
  even NONRES in the variant that has it whole in the file.

In the first eight variants, the branch gives the same results, and main
refuses the six whose table is cut.
