# MFC42 dialog callbacks on Windows 98 SE

The program calls the ANSI runtime by ordinal and supplies its own
InitApplication, InitInstance and ExitInstance methods. It overrides
the control's WindowProc to answer a private message and forwards the
others. DoDataExchange rejects a nonnumeric edit with Fail. After the
dialog stays open the probe fills in a valid value and posts OK again.
The second dialog destroys the attached control and posts Cancel.
Each command callback checks placement against its original rectangle
and the work area. The first template starts at the origin, the second
at (10, 20). The log checks the application and resource handles, the
dialog template and parent, the vtable slots, the data exchange object,
the life of the controls and a list box read before and after an invalid
index. Offsets in the log are bytes. Slots are zero based. This probe
records the return value of AfxWinMain after a posted command. A mouse
click can produce a different value.

Two plain dialogs at the end show what a modal dialog leaves in the
application's m_msgCur (bytes 52 to 79), which the probe fills first. A
Cancel posted from OnInitDialog leaves its whole message there: window,
message, wParam, lParam, time and point. One sent from there leaves all of
it as it was. MFC42 4.21.7022 gives the same log.

The second template lives only in a resource DLL. The probe changes
the module state's resource handle while leaving the app instance
alone. In this dialog the list is owner drawn without LBS_HASSTRINGS.
One four-byte item has a NUL in byte four and another has none. The
probe also checks that GetProcAddress finds ordinal 1168 but not the
internal dispatch name. The invoke helper pushes the explicit arguments
for each call and checks that ESP returns to the starting value.

The helper first runs itself in a separate process with InitApplication
returning FALSE. Its exit code records which callbacks ran (1 for
InitApplication, 2 for InitInstance and 4 for ExitInstance) and whether
AfxWinMain returned -1 (8). During normal modal teardown the derived
control reads its window handle before and after the base WindowProc
handles WM_NCDESTROY. A procedure installed before DDX_Control checks
the handle inside that call. The same list wrapper is reused in the
second dialog without installing the procedure again. The probe checks
where the object holds that procedure during and between the dialogs.
During live CWnd destruction the derived method does not receive
WM_NCDESTROY.

A second control consumes WM_NCDESTROY without calling its base. Its
wrapper stays in static storage for the rest of the run. The probe
checks the numeric handle field after DestroyWindow and after DoModal.
It never uses that value as a window again.

The main process runs a modal application that returns FALSE from
InitInstance. It checks the default exit value after a posted Cancel
and overrides it with 73. The validation callback calls Fail directly
without preparing a control or installing exception handlers. The
resource test selects an existing template, and the menu test repeats
a lookup during the same dialog. These cases do not establish extension
DLL search, modeless message processing, general object layouts or menu
lifetime beyond that lookup.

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
