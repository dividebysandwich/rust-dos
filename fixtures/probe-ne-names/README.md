# A module whose table of non-resident names is cut short

The NE header gives the size of a module's table of non-resident names.
In BIVBX102.DLL, which Activision's Atari 2600 Action Pack comes with
(#5229), that size leaves out the empty name that ends such a table. This
probe records what Windows 98 SE does with such modules.

## The program

`cut.py` makes 14 variants of `nresdll.dll`, whose function NONRES has
its name in the table and whose RESIDENT has its in the table of resident
names. Each variant has its table at the end of the file.

- Two tables are whole, and one of these has a second name, JUNK.
- The header's size cuts nine: at the empty name, in or before the last
  ordinal, in the last name, and with the file ending there.
- Three of the nine are 32 bytes, the size in BIVBX102.DLL. Windows
  gives memory in steps of 32 bytes, so a block for such a table has
  nothing over in which a 0 could end it.
- Two run past the end of the file, by 1 and by 40 bytes, and one starts
  4096 bytes past it.

JUNK has NONRES's ordinal, so GetProcAddress finds it wherever Windows
reads the name, as the whole table with JUNK shows. Where the size cuts
the last ordinal in two, the byte after the cut is 1 in place of the
ordinal's own 0. If Windows took that byte, the ordinal would be 102h,
which the module doesn't have.

`nresprb.c` loads each variant, calls NONRES by its name and by its
ordinal and RESIDENT by its name, and looks JUNK up. Before each load it
fills 300 blocks of memory with 55h and frees them, so that a 0 after
the table isn't there by chance. Then it starts `impord.exe` and
`impname.exe`, which import NONRES by ordinal and by name, with some of
the variants as their NRESDLL.DLL. It also starts two copies of
`impord.exe` whose own table is cut or runs past the end of the file,
and counts their icons with ExtractIcon. The results go to
`C:\PRB\NRESPRB.TXT`.

`build.sh` builds it all with Open Watcom 2.0 beta (the build of
2026-10-01). The variants go to `C:\PRB` on the guest.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos** on the built-in Windows: main at f240a1ec0
  (`results-rust-dos-main.txt`) and the pull request's branch at
  2dc182771 (`results-rust-dos-branch.txt`).

With a `--put` for each DLL that `cut.py` makes and for the four programs
`IMPORD.EXE`, `IMPNAME.EXE`, `IMPCUT.EXE` and `IMPPAST.EXE`, as for
`WHOLE.DLL`:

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

- Every variant loads, and its functions are found by ordinal and by a
  resident name.
- The table ends where the header's size says. JUNK is found inside the
  table and not after it.
- A last ordinal without its high byte still works, with 0 for that
  byte. It is neither the 1 that follows in the file nor, in the table
  of 32 bytes, what an earlier block of memory held.
- A last name that is cut, or that has no byte of its ordinal, isn't
  found.
- Where the table runs past the end of the file, even by a byte, no name
  in it is found, not even NONRES, which is there whole.
- A program that imports a function by ordinal gets it from each of the
  variants tried. One that imports it by a name that isn't found starts
  all the same, without the function.
- A program whose own table is cut or runs past the end of the file
  starts, and ExtractIcon finds its icon.

The branch gives the same results. Main refuses each module and program
whose table is cut or runs past the end of the file.
