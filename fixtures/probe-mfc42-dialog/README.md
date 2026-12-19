# MFC42 dialog callbacks on Windows 98 SE

The program calls the ANSI runtime by ordinal and supplies its own
InitInstance, OnInitDialog and DoDataExchange methods. It posts OK and
Cancel on successive dialogs. Each callback checks placement against
its original rectangle and the work area. The first template starts at
the origin, the second at (10, 20). The log checks the application
and resource handles, the dialog template and parent, the vtable slots,
the data exchange object, the life of the controls and a list box read
before and after an invalid index. Offsets in the log are bytes. Slots
are zero based. This probe records the return value of AfxWinMain after
a posted command. A mouse click can produce a different value.

The second template lives only in a resource DLL. The probe changes
the module state's resource handle while leaving the app instance
alone. In this dialog the list is owner drawn without LBS_HASSTRINGS.
Its four-byte item has a NUL in byte four. The probe also checks that
GetProcAddress finds ordinal 1168 but not the internal dispatch name.

Use an x86 Visual Studio 2019 developer command prompt to build the
probe in an empty private folder. For PowerShell, set `$root` to the
checkout, `$build` to that folder, `$work` to a new run directory, `$box`
to 86Box and `$image` to the standard Windows 98 SE image. This run used
the image's own MFC42.DLL.

Read the DLL's import names in order from a private copy of that
version, with Python and pefile. Set `$mfc` to the DLL's path. This
returned MSVCRT, KERNEL32, GDI32 and USER32, in that order.

```powershell
python -c "import pefile,sys; print([d.dll.decode() for d in pefile.PE(sys.argv[1]).DIRECTORY_ENTRY_IMPORT])" $mfc
```

```powershell
$src = "$root/fixtures/probe-mfc42-dialog"
Push-Location $build
rust-dos-lock shared --name mfc-dialog-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name mfc-dialog -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$build/other.dll=C:\OTHER.DLL" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $work --out "$build/results.txt"
```
