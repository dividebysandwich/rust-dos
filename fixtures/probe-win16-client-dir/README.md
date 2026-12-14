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

Three variants of Q4264.DLL export different functions. With the current
directory set to `C:\ALT`, the copy there wins. After a change to
`C:\WINDOWS`, the executable directory wins over PATH. QP4264.DLL is
present only on PATH and confirms that the last location works. The
probe puts the PATH variants in both `C:\WINDOWS\COMMAND` and `C:\` for
the two systems' different default paths. It checks GetModuleHandle for
the module being tested before each load here too.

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
    --put "$P/parent.dll"='C:\ALT\PARENT.DLL' \
    --put "$P/beside.dll"='C:\PRB\Q4264.DLL' \
    --put "$P/here.dll"='C:\ALT\Q4264.DLL' \
    --put "$P/pathdir.dll"='C:\WINDOWS\COMMAND\Q4264.DLL' \
    --put "$P/pathdir.dll"='C:\Q4264.DLL' \
    --put "$P/qp4264.dll"='C:\WINDOWS\COMMAND\QP4264.DLL' \
    --put "$P/qp4264.dll"='C:\QP4264.DLL' \
    --put "$P/child.dll"='C:\PRB\XEXEC.EXE' \
    --put "$P/child.dll"='C:\PRB\XBARE' \
    --run 'C:\PRB\PRB.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --out results-win98se-86box.txt
```

On rust-dos 1ad5abebc both calls missed the import, bare CHILD.DLL
and XBARE, and chose PATH over the executable directory. LoadLibrary
also found CHILD.DLL when given its absolute path without the extension.
