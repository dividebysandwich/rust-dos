# A Win32 program asking Win16 to load a library

The probe starts in `C:\PRB`, changes directory to `C:\` and uses
`QT_Thunk` to call Win16 KERNEL.LoadLibrary and LoadModule with a null
parameter block. PARENT.DLL imports CHILD.DLL by module name. There
is a copy of PARENT.DLL in each directory named below and just one
CHILD.DLL, beside the executable.

Windows 98 SE finds the dependency from either parent location and finds
the child by name as well as by absolute path. A missing file returns 2.
A request without an extension finds the exact file (XBARE). Neither
CHILD.DLL nor XEXEC.EXE matches a request without its extension. XBARE
and XEXEC.EXE are copies of CHILD.DLL. The probe checks that neither
PARENT nor CHILD is loaded before each case via Win16 GetModuleHandle
and calls FreeLibrary after each successful load.

The remaining cases distinguish copies by their exports. The probe checks
each name with both calls, directly and through an absolute parent in
`C:\TREE` that imports that name. Before each load it checks that neither
module is loaded. On success it identifies the chosen library by export,
using Win16 GetModuleHandle to find the imported module.

- In `C:\ALT`, the current directory wins over the executable directory
  and PATH for Q4264. From `C:\TREE`, the executable directory wins
  over PATH for the same name.
- With `C:\ALT` current, the Windows directory (QW4264) and the system
  directory (QS4264) each win over the executable directory.
- QP4264 tests PATH alone. The root and `C:\WINDOWS\COMMAND` copies
  have different exports. The probe checks the winning directory
  against the process PATH. Windows 98 SE selects COMMAND and rust-dos
  selects the root, each on its respective PATH.
- QM4264 is absent. Its parent is present. Both the direct request and
  the load of that parent return 2.

Build in a private copy with Open Watcom 2.0, with `WATCOM` set and its
`binnt` directory on PATH. Run `build.cmd` there and give that directory
as `$P` from the repository root. See `docs/guest-probes.md` for the
86Box machine and Windows 98 SE image.

```sh
rust-dos-lock shared --name probe-win16-client-dir -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put "$P/prb.exe"='C:\PRB\PRB.EXE' \
    --put "$P/parent.dll"='C:\PRB\PARENT.DLL' \
    --put "$P/child.dll"='C:\PRB\CHILD.DLL' \
    --put "$P/q4264-here.dll"='C:\ALT\Q4264.DLL' \
    --put "$P/q4264-beside.dll"='C:\PRB\Q4264.DLL' \
    --put "$P/qw4264-beside.dll"='C:\PRB\QW4264.DLL' \
    --put "$P/qw4264-inwin.dll"='C:\WINDOWS\QW4264.DLL' \
    --put "$P/qs4264-beside.dll"='C:\PRB\QS4264.DLL' \
    --put "$P/qs4264-insys.dll"='C:\WINDOWS\SYSTEM\QS4264.DLL' \
    --put "$P/q4264-rootdir.dll"='C:\Q4264.DLL' \
    --put "$P/q4264-cmddir.dll"='C:\WINDOWS\COMMAND\Q4264.DLL' \
    --put "$P/qp4264-rootdir.dll"='C:\QP4264.DLL' \
    --put "$P/qp4264-cmddir.dll"='C:\WINDOWS\COMMAND\QP4264.DLL' \
    --put "$P/nq4264.dll"='C:\TREE\NQ4264.DLL' \
    --put "$P/nqp4264.dll"='C:\TREE\NQP4264.DLL' \
    --put "$P/nqw4264.dll"='C:\TREE\NQW4264.DLL' \
    --put "$P/nqs4264.dll"='C:\TREE\NQS4264.DLL' \
    --put "$P/nqm4264.dll"='C:\TREE\NQM4264.DLL' \
    --put "$P/parent.dll"='C:\ALT\PARENT.DLL' \
    --put "$P/child.dll"='C:\PRB\XEXEC.EXE' \
    --put "$P/child.dll"='C:\PRB\XBARE' \
    --run 'C:\PRB\PRB.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --out results-win98se-86box.txt
```

On rust-dos 1ad5abebc both calls missed the import, bare CHILD.DLL
and XBARE, and chose PATH over the executable directory. LoadLibrary
also found CHILD.DLL when given its absolute path without the extension.
