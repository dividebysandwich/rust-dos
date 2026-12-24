# A module whose table of non-resident names is cut short

The NE header gives the size of a module's table of non-resident names.
In BIVBX102.DLL, which Activision's Atari 2600 Action Pack comes with
(#5229), that size leaves out the empty name that ends such a table. This
probe records what Windows 98 SE does with such modules.

## The program

`cut.py` makes 18 variants of `nresdll.dll`, whose function NONRES has
its name in the table and whose RESIDENT has its in the table of resident
names. Each variant has its table at the end of the file.

- Two tables are whole, and one of these has a second name, JUNK.
- The header's size cuts nine: at the empty name, in or before the last
  ordinal, in the last name, and with the file ending there.
- Three of the nine are 32 bytes, the size in BIVBX102.DLL. GlobalAlloc
  gives 32 bytes for that size, and more for the other cut sizes
  (`fixtures/probe-win16-globaldosalloc`), so a table read into such a
  block would have nothing after it.
- Three run past the end of the file: by 1 byte, by 40, and by 40 with
  the empty name there. One starts 4096 bytes past it.
- Three have JUNK after a whole NONRES: cut in JUNK's name, cut before
  its ordinal, and with a size 1 byte past the end of the file.

JUNK has NONRES's ordinal, so GetProcAddress finds it wherever Windows
reads the name, as the whole table with JUNK shows. Where the size cuts
the last ordinal in two, the byte after the cut is 1 in place of the
ordinal's own 0. If Windows took that byte, the ordinal would be 102h,
which the module doesn't have.

`nresprb.c` loads each variant, calls NONRES by its name and by its
ordinal and RESIDENT by its name, and looks JUNK up. Before each load it
fills 300 blocks of memory with 55h and frees them, which makes a 0 by
chance after the table less likely. Whether Windows reads the table into
that memory isn't known. Then it starts `impord.exe` and `impname.exe`,
which import NONRES by ordinal and by name, with some of the variants as
their NRESDLL.DLL. It also starts copies of `impord.exe` whose own table
is cut, runs past the end of the file or starts past it, some of them
through COMMAND.COM too, and counts the icons of programs and DLLs with
ExtractIcon. Last it runs `nres32.exe`, a Win32 program that calls
ExtractIconA, ExtractIconExA and CreateProcessA on the same files. The
results go to `C:\PRB\NRESPRB.TXT`.

`nresnew.c` is a second library, with a DllEntryPoint and a type library in
its resources (`typelib.py` makes that from the one of rust-dos's OLEAUT32
tests). `cut.py` makes three variants of it marked for Windows 3.10 and
three marked for 4.0: the table whole, cut before the ordinal of
DllEntryPoint, the last name, and with a size past the end of the file. In
one more, for 4.0, DllEntryPoint is a resident name. The program loads the
ones for 4.0, whose entries write that they ran, and opens the others with
the 16-bit LoadTypeLib. It does each of these in a copy of itself, as a
call may end that.

`build.sh` builds the 16-bit part with Open Watcom 2.0 beta (the build of
2026-10-01), and `build.cmd` `nres32.exe` with Visual Studio 2019. The
variants go to `C:\PRB` on the guest.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos** on the built-in Windows: main at f240a1ec0
  (`results-rust-dos-main.txt`) and the pull request's branch at
  2dc182771 (`results-rust-dos-branch.txt`).

With a `--put` for each DLL that `cut.py` makes and for the programs
`IMPORD.EXE`, `IMPNAME.EXE`, `IMPCUT.EXE`, `IMPPAST.EXE`, `IMPOFF.EXE` and
`NRES32.EXE` and for `NRESNEW.TLB`, as for `WHOLE.DLL`:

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
  byte, where the next byte in the file is 1.
- A last name that is cut, or that has no byte of its ordinal, isn't
  found. The names before it are.
- Where the table runs past the end of the file, even by a byte, or
  starts past it, no name in it is found, whole ones included.
- A program that imports a function by ordinal gets it from each of the
  variants tried. One that imports it by a name that isn't found starts
  too. GetProcAddress doesn't find the name then. The import isn't null:
  "an address" in the results means only that. What a call of it does is
  #5271's matter.
- A program whose own table lacks only the empty name, runs past the end
  of the file or starts past it starts, from WinExec, from COMMAND.COM and
  from Win32's CreateProcess. ExtractIcon, and Win32's ExtractIcon and
  ExtractIconEx, find the icon of such programs and DLLs.

- The 16-bit LoadTypeLib reads the type library in a DLL with each of the
  three tables.
- A library marked for Windows 4.0 loads with each of them. Its
  DllEntryPoint runs only if that is a resident name, so losing it from
  this table changes nothing. It runs again when the library goes.
- GetProcAddress of the name that is cut before its ordinal ended the
  program for the library marked for 4.0, and found nothing for
  `nresdll.dll`. Windows seems to take what follows in memory for the
  ordinal. In rust-dos the name isn't found.

The branch gives the same results but for that last call, for
DllEntryPoint, which rust-dos calls from this table too and not when the
library goes, on main as well (#5279), and for the four programs started
through COMMAND.COM, which write nothing within the 5 seconds that the
probe waits. The one with a whole table doesn't either, on main and on
the branch (#5272). Main loads the variants whose table is whole, and no
other. It finds no icon in a file whose table isn't whole, a program with
such a table writes nothing there, and one whose NRESDLL.DLL has such a
table doesn't start.

The probe turns the error messages of the system off, so it doesn't show
whether Windows warns about any of these files.
