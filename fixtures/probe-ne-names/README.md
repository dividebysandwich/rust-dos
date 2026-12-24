# A module whose table of non-resident names is cut short

The NE header gives the size of a module's table of non-resident names.
In BIVBX102.DLL, which Activision's Atari 2600 Action Pack comes with
(#5229), that size leaves out the empty name that ends such a table. This
probe records what Windows 98 SE does with such modules.

## The program

`cut.py` makes six variants of `nresdll.dll`, which has one function,
NONRES, in the table. Each has the table at the end of the file with
another size in the header, and other bytes after it. `nresprb.c` loads
each one, looks up NONRES and JUNK, a name that is in the file only after
the table, calls NONRES, and writes the results to `C:\PRB\NRESPRB.TXT`.

`build.sh` builds it all with Open Watcom 2.0 beta (the build of
2026-10-01). The variants go to `C:\PRB` on the guest.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**, main and this pull request's branch, on the built-in
  Windows: `results-rust-dos-main.txt` and
  `results-rust-dos-branch.txt`.

## What Windows 98 SE does

- Every variant loads.
- The table ends where the header's size says. The name after it isn't
  found.
- A last ordinal without its high byte still works, with 0 for that
  byte. A last name that is cut isn't found.
