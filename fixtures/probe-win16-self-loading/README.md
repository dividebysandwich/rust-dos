# How Windows starts a program that loads its own segments

This probe was for #602. GeoSafari History is a Win16 program with the
NE header's SELFLOAD flag (0800h): segment 1 is a loader, whose BootApp
and LoadAppSeg Windows calls to load the other segments. The probe
shows what Windows 98 SE does around that loader when another program
starts such a program: on which task and stack the loader runs, what
WinExec and LoadModule give, who owns the blocks the loader allocates,
the registers the program starts with, and whether USER and GDI have
the ordinals GeoSafari History's loader asks EntryAddrProc for.

`mkself.py` writes the self-loading programs from `loader.asm` (the
loader, segment 1) and `code.asm` (the code, segment 2). Segment 3 is
the automatic data segment: a minimum allocation of 100h bytes, a local
heap of 400h, a stack of 1000h, and SS:SP 3:0000 in the header. The
loader's options, the number after `SELFP` in hex, say what BootApp
does:

| Program | BootApp loads itself | DGROUP's block | BootApp returns |
|---|---|---|---|
| SELFP2 | segments 3 and 2 | 100h | 1 |
| SELFPE | segments 3 and 2 | 1900h | 0 |
| SELFP16 | segments 3 and 2 | 1900h | the DGROUP's handle |
| SELFP12 | segments 3 and 2 | 100h | the DGROUP's handle |

BootApp gives each segment a block with MyAlloc and a size of 0, then
calls its own LoadAppSeg for them, which gives the block its size with
GlobalReAlloc (with the heap and the stack for the DGROUP, 1900h, where
the table says so) and reads the segment from the file. Each logs its
task, SS and BP. At the program's entry point, segment 2 calls the
loader's `entry_log`, which logs the registers Windows started it with,
its task and PDB, SP and the limit of SS, then gives up its turn 100
times and exits.

`selfpar.c` (SELFPAR.EXE, and SELFSML.EXE, a copy that runs only the
SELFP12 case) starts them and logs what it sees; its comment says in
what order. All write `C:\PRB\SELF.TXT`, each line with
the file closed after it, so the lines are in the order they ran.

`selfpar.c` run as SELFLIB.EXE, another copy, starts three programs
that import from a library that loads its own segments. The library is
DUNZIP.DLL from the root of the disc of Monty Python's Complete Waste of
Time, whose setup imports from it and loads its own segments too. The
library isn't in the repository.

- SELFI is SELFP16 with DUNZIP.DLL as its second module. Its BootApp
  logs first what GetProcAddress gives for that module's DUNZIP
  function, which the setup's loader relocates its imports with.
- SELFN (`selfn.c`) is an ordinary program that imports DUNZIP. It logs
  the address its import got.
- SELFM is SELFP16 with SELFD.DLL as its second module, a library that
  `mkself.py` writes from `loader.asm` and `libcode.asm`. Its loader
  doesn't call SetOwner for the blocks it allocates, as DUNZIP.DLL's
  does. SELFLIB also loads SELFD.DLL itself.

SELFRES.EXE, another copy, asks what such a library's BootApp can return:

- SELFO (`selfn.c` too) is an ordinary program that imports ordinal 1 of
  SELFD, which has no exports, and yields 100 times.
- SELFL2.DLL and SELFLE.DLL have the loaders of SELFP2 and SELFPE, whose
  BootApp gives 1 and 0. SELFLF.DLL is SELFD with the loader's segment
  fixed. SELFRES loads all three.
- SELFM2 and SELFME are SELFM with SELFL2 and SELFLE in SELFD's place.

SELFREI.EXE, the last copy, asks that of the modules that import from such
a library, before it is loaded for the first two:

- SELFM2, then SELFDE.DLL with LoadLibrary: an ordinary library
  (`selfn.c`) that imports from SELFLE.
- SELFOE, SELFO with SELFLE in SELFD's place.
- SELFD2.DLL, SELFDE with SELFL2 in SELFLE's place, which SELFM2 left
  loaded.

SELFSTK.EXE, another copy, starts programs with other sizes in the
header and logs the heap, the stack and SS:SP that Windows has in their
module databases. All but these numbers is as in SELFP16, SELFD or, for
the ordinary programs, SELFN:

| Module | Heap | Stack | SP |
|---|---|---|---|
| SELFP16 | 400h | 1000h | 0 |
| SELFT1 | 400h | 4000h | 0 |
| SELFT2 | 200h | 800h | 0 |
| SELFT3 | 2000h | 1000h | 0 |
| SELFT4 | 400h | 1000h | 1100h |
| SELFT5, a library | 400h | 1000h | 0 |
| SELFT6 | 400h | 0 | 0 |
| SELFN1, ordinary | 400h | 800h | 0 |
| SELFN2, ordinary | 400h | 4000h | 0 |
| SELFN3, ordinary, with EF10h bytes of data | 400h | 800h | 0 |
| SELFN4, with E000h | 1000h | 800h | 0 |
| SELFN5, with E700h | 400h | 800h | 0 |
| SELFN6, with EC00h | 0 | 800h | 0 |
| SELFN7, with EF10h | 400h | 800h | EF00h |
| SELFN8, with E800h | 400h | 800h | 0 |
| SELFN9, with E7FEh | 400h | 800h | 0 |
| SELFNA, with 0, which stands for 64 KB | 0 | 6000h | 0 |
| SELFNB, with 110h | FFFFh | 800h | 0 |
| SELFNC, with E7EEh | 400h | 800h | 0 |
| SELFND, with E7F0h | 400h | 800h | 0 |

It also gives SELFN3.EXE and SELFN5.EXE to LoadLibrary. `sizes.py` makes
the programs from SELFN3 on out of SELFN1.

`build.sh` builds everything with fasm and Open Watcom 2.0 (set
`WATCOM` to its folder).

## The runs

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed disk image, with SELFPAR on the `run=` line of `WIN.INI`.

```
rust-dos-lock shared --name guest-probe-self-loading -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put SELFP2.EXE='C:\PRB\SELFP2.EXE' \
    --put SELFPE.EXE='C:\PRB\SELFPE.EXE' \
    --put SELFP12.EXE='C:\PRB\SELFP12.EXE' \
    --put SELFP16.EXE='C:\PRB\SELFP16.EXE' \
    --put SELFPAR.EXE='C:\PRB\SELFPAR.EXE' \
    --put SELFSML.EXE='C:\PRB\SELFSML.EXE' \
    --run 'C:\PRB\SELFPAR.EXE' --log 'C:\PRB\SELF.TXT' --done done \
    --settle 60 --out results-win98se-86box.txt
```

`results-win98se-86box.txt` is that run's log. The same command with
`--run 'C:\PRB\SELFSML.EXE'` and `--timeout 300` starts only
SELFP12. That run never ends (below), and
`results-win98se-86box-small.txt` has the lines the script printed when
it gave up. `results-rust-dos.txt` and `results-rust-dos-small.txt` are
the two commands' logs on rust-dos's built-in Windows (`--rust-dos`),
on the build of the pull request that added the probe.

`results-win98se-86box-library.txt` and `results-rust-dos-library.txt`
are the logs of the same command with SELFLIB.EXE, SELFI.EXE, SELFM.EXE,
SELFN.EXE, SELFD.DLL and DUNZIP.DLL put in `C:\PRB` and
`--run 'C:\PRB\SELFLIB.EXE'`. `results-win98se-86box-imports.txt` and
`results-rust-dos-imports.txt` are those with SELFRES.EXE, SELFO.EXE,
SELFM2.EXE, SELFME.EXE, SELFD.DLL, SELFL2.DLL, SELFLE.DLL and SELFLF.DLL,
and `--run 'C:\PRB\SELFRES.EXE'`. `results-win98se-86box-importers.txt` and
`results-rust-dos-importers.txt` are those with SELFREI.EXE, SELFM2.EXE,
SELFOE.EXE, SELFDE.DLL, SELFD2.DLL, SELFL2.DLL and SELFLE.DLL, and
`--run 'C:\PRB\SELFREI.EXE'`. `results-win98se-86box-stacks.txt` and
`results-rust-dos-stacks.txt` are those with SELFSTK.EXE, SELFP16.EXE,
SELFT1.EXE to SELFT4.EXE, SELFT5.DLL, SELFT6.EXE, SELFN1.EXE to
SELFN9.EXE and SELFNA.EXE to SELFND.EXE, and
`--run 'C:\PRB\SELFSTK.EXE' --settle 30` without `--done`, since its last
program stops it on Windows 98 (below).

Handles, selectors and BP differ from run to run.

## What it shows

- BootApp and LoadAppSeg run inside WinExec, before it returns, in the
  task that calls it and on its stack: `BootApp task=279E ss=26D7`, the
  parent's task and its DGROUP's selector (`Parent task=279E
  instance=26D6`). No LoadAppSeg runs after WinExec returns: the loader
  of each program loaded both segments itself, and Windows called
  LoadAppSeg for none.
- WinExec gives what BootApp returns. For SELFP16 that is the DGROUP's
  handle, `Parent WinExec SELFP16 = 24CE`, which is also the task's
  instance (`instance=24CE`, DI at the entry point). SELFP2's BootApp
  returns 1, and WinExec gives 1 with no task made, and leaves the
  module loaded (`Parent after 2000 yields: module=26A7`). SELFPE's
  returns 0, and WinExec gives 8 and unloads the module
  (`module=0000`).
- MyAlloc's blocks belong to the new task. For SELFP16, segment 2's and
  segment 3's owner is 2666, the task that runs (`Entry task=2666`,
  TOOLHELP type 4, a task database). When SELFP16 is started twice,
  the second time with LoadModule while the first runs, and the first
  ends, segment 2 is gone (`Segment 2 ... found=0`) while the second
  task still runs: Windows frees the blocks with the task that owns
  them. That second task then faults in its code segment, and Windows
  shows its "illegal operation" box (seen on the machine's screen,
  not logged).
- The second task's DGROUP is a new block that Windows puts in the
  segment table and has LoadAppSeg fill, with the file handle FFFFh
  (`LoadAppSeg seg=0003 file=FFFF`), owned by the module and typed as
  a DGROUP (`owner=24AF type=1`). Its SI is the first task's instance
  (`si=26DE`).
- The registers at the entry point, with SP 0 in the header: AX and BP
  0, DX 0 but once (SELFI's is E8AC), BX 1400h, CX 0400h (the heap), SI
  the previous instance or 0, DI the instance, DS and SS the DGROUP, ES
  the PDB, and SP 1500h:
  `Entry ... ax=0000 bx=1400 cx=0400 dx=0000 si=0000 di=24CE bp=0000`,
  `Entry2 sp0=1500 ... ss=24CF ds=24CF ... es=2657`. BX is the stack's
  size, and SP the minimum allocation and that.
- A program's stack is at least 1400h bytes (5 KB), whatever its heap,
  and whether Windows or its own loader loads it. The module database has
  that size at 12h: 1400h for 0, 800h and 1000h in the header, and 4000h
  for 4000h. The loaders, which add the minimum allocation and the
  database's heap and stack, make the DGROUP that much bigger (`lim=18FF`,
  `lim=44FF`, `lim=16FF`, `lim=34FF`). The database's SP (18h) is the end
  of that stack when the header has 0 (`ss:sp=0003:1500`), and else the
  header's (`ss:sp=0003:1100`). A library's stack stays as the header has
  it (SELFT5, `stack=1000`).
- An ordinary program whose data, stack of 1400h at least and heap don't
  fit into a segment doesn't start: WinExec gives 8 for SELFN3, SELFN4,
  SELFN6 to SELFN9 and SELFNB (`Parent WinExec SELFN8 = 0008`), which but
  for SELFNB all fit with the header's stack. The largest sum that starts
  is SELFND's, FFF0h, and the smallest that doesn't is SELFN9's, FFFEh.
- SELFNA, with a minimum allocation of 0, starts, in a block of 64 KB
  with SP at 6000h. The log ends there: the program faults, and Windows'
  "illegal operation" box stops all 16-bit programs (seen on the
  machine's screen, not logged).
- A minimum allocation of 0 with a heap of 400h started and faulted in
  the same way in a run whose log isn't here.
- Not tried: sums between FFF0h and FFFEh, a program that loads its own
  segments and has a sum that large, a minimum allocation of 0 with a
  larger heap, and a stack in another segment.
- LoadLibrary gives 5 for a program's file, SELFN3's and SELFN5's.
- With a DGROUP block too small for that stack (SELFP12, 100h bytes),
  WinExec never returns: the log stops after the last LoadAppSeg, and
  SELFP12's entry point never logs.
- GetProcAddress finds USER's ordinal 275 and GDI's 105, 129, 130 and
  131 (`GetProcAddress USER #275 = 17DF:0498` and the lines after it).
- A library that loads its own segments has them before the loader of a
  program that imports from it runs: GetProcAddress gives SELFI's
  BootApp an address (`BootApp ... proc=268F:A44A`). SELFD's BootApp runs
  before SELFM's (`module=2747` is SELFD, `module=267F` SELFM), in the
  same task, the parent's.
- The blocks SELFD's loader allocated belong to SELFM's task
  (`owner=2676`), and to the parent's when the parent loads SELFD
  (`owner=279E`).
- An ordinary program's import from such a library has the function's
  address: `SELFN import=24EFA44A GetProcAddress=24EFA44A`.
- An ordinary program's task gets the blocks of such a library too: with
  SELFO, which Windows loads itself, SELFD's belong to `26BE`, SELFO's
  task.
- The entry point of a library runs after its loader, with AX 1, ES and
  SI 0, DX and DS its DGROUP, CX its heap and DI its instance: at
  InitTask for SELFO, whose task logs `Entry task=26BE`, and before
  LoadLibrary returns for the parent. SELFM doesn't call InitTask, and
  SELFD's entry point never runs for it.
- A library's BootApp that returns 0 (SELFLE) makes LoadLibrary give 0,
  and WinExec of a program that imports from it 8 (`Parent WinExec SELFME
  = 0008`, and the same for SELFOE, which Windows loads itself). The
  program's own loader doesn't run, and both modules go. LoadLibrary of
  an ordinary library that imports from it gives 0 (`SELFDE = 0000,
  module=0000`).
- One that returns 1 (SELFL2) makes LoadLibrary give 1. Its entry point
  doesn't run, and the module stays loaded (`module=267F`). WinExec of a
  program that imports from it gives 1 too: the program goes, and the
  library stays (`Parent WinExec SELFM2 = 0001`). The blocks its loader
  allocated then belong to a module database, and not to the task that
  called WinExec (`owner=26A7`, `type=6`). SELFL2's BootApp had loaded
  its segments before it returned. Once the library is
  loaded, that program starts, and SELFD2 loads.
- LoadLibrary gives 0 for SELFLF, which is SELFD with its loader's
  segment fixed, and its loader doesn't run.

## rust-dos

On the pull request's build, rust-dos matches these lines, with these
differences:

- USER's 275 and GDI's 105, 129, 130 and 131 aren't in the built-in
  modules: GetProcAddress gives 0, and EntryAddrProc gives the loader a
  stub that logs a call to a missing function.
- After SELFP2's BootApp returns 1, WinExec gives 1 too, but the module
  goes (`module=0000`). Windows 98 keeps a module it made no task for.
- The second task's DGROUP is a copy of the segment from the file
  (`data=4744`), with no LoadAppSeg call (#3780).
- SELFP12 starts, with SP past the end of its stack segment
  (`sslim=00FF`, `sp0=1500`), where Windows 98's WinExec never returns.
- The segment table's flags keep the file's bits (`flags=1C16` where
  Windows has 5456), block sizes are rounded less, and TOOLHELP's task
  database is 200h bytes, not 220h. An ordinary program's local heap
  starts up to 30h bytes nearer to its stack than on Windows, and the
  stack's bounds in its data segment are 4 bytes lower
  (`Local heap at FB30, stack E796 FB00 FB00` there, `FB00` and
  `E792 FAFC FAFC` here).
- DUNZIP.DLL's third segment has a block as soon as its loader has run.
  On Windows 98 its handle has none yet (`found=0`). Its fourth has the
  type of a DGROUP, where Windows gives that of a code segment.
- A library's entry point gets ES and AX with its DGROUP, and BX and DX 0,
  where Windows 98 has ES 0, AX 1 and DX the DGROUP (#5132).
- LoadLibrary loads a program's file (#5613).
- The loaders run with the caller's DS, where Windows 98 has another
  selector (`ds=015F`).
- SELFLF loads, although its loader's segment is fixed. No library that
  works on Windows 98 is like it.
- The blocks of a library that WinExec leaves loaded belong to that
  library's module. On Windows 98 the module database that has them is
  another one, whose name the log doesn't have.
- An import of an ordinal that the library doesn't export (SELFO's) gets
  the stub that logs a call to a missing function, another address than
  Windows 98's.
- The task's saved SP differs, as its stack holds other things.
