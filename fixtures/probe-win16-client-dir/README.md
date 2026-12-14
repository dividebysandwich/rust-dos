# A Win32 program asking Win16 to load a library

The test program runs in `C:\PRB`, changes directory to `C:\` and uses
`QT_Thunk` to call Win16 KERNEL.LoadLibrary. PARENT.DLL imports CHILD.DLL
by module name. There is a copy of PARENT.DLL in each directory named
below and just one CHILD.DLL, beside the executable.

Windows 98 SE finds the dependency from either parent location and finds
the child by name as well as by absolute path. A missing file returns 2.
LoadModule with a null parameter block also finds the import and the
child by name, and returns 2 for an absent file. The probe calls
FreeLibrary after each successful load. The results show
whether the name resolves, without testing precedence between copies.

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
    --run 'C:\PRB\PRB.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --out results-win98se-86box.txt
```

On rust-dos 1ad5abebc the two parent loads and the bare child load
returned 2, as did both LoadModule calls for existing files. The absolute
child and absent file matched Windows.
