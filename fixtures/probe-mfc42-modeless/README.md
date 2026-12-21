# Modeless MFC42 dialog creation

The driver inside AfxWinMain constructs its own dialog (324) and calls
the template overload of CDialog::Create (2086). It substitutes an
OnInitDialog method that records the live window, then destroys the
window with CWnd::DestroyWindow (2446) and the object with 641.
FromHandle (2864) identifies the original object both during the
callback and after Create returns.

The app and ONE both define 101. The extension alone defines 102.
The app also defines a named popup and a child dialog. The parent
column checks GetParent against the supplied window or, in the main
case, the application's main window. With neither, it checks for
NULL. The saved parent from the constructor remains null. The
original numeric ID survives a different or named template. The
template field takes the new argument even when lookup fails.
The probe seeds last error with 4242 before each Create.

Both Windows 98 SE runs agree on the six successful cases. The
additional missing template runs only with the game's local 4.21
runtime. It returned zero without calling OnInitDialog on this
sequence. A system DLL run and a longer 4.21 sequence with an extra
dialog did not complete this optional case. No general result is
claimed for a missing template.

## Commands and destruction

A second build defines ACTIONS and uses the same application template
twice. Both Windows 98 SE runtimes use CWnd::WindowProc in slot 40
and a command handler distinct from CCmdTarget::OnCmdMsg in slot 5.
The helper overrides WindowProc, handles one custom message with
return value 73 and forwards the others to CWnd::WindowProc. Clicking
the OK button invokes OnOK. WM_CLOSE posts a Cancel command. The
helper dispatches it and observes OnCancel. Both button overrides
keep the window alive.

An explicit DestroyWindow reaches the derived procedure for WM_DESTROY
and WM_NCDESTROY. In the second case the object is destroyed while
still attached. Neither message reaches that override. In both cases
the handle is gone and the object detached after destruction.

The DEFAULTS build starts with the native default constructor (326).
The built-in library lacks that export, so the helper uses the numeric
constructor (324) with ID zero there. It requires the ID, template and
saved parent fields to start at zero in either case. The comparison
checks these constructor labels separately. It tests Create from
this initial state, without claiming support for ordinal 326.

Create sets the ID to 101 for the numeric template. With the named
template it stays zero. The helper shows each popup, checks that it is
visible, then clicks OK on the first or sends IDCANCEL on the second,
without overriding the command handlers. Each window is hidden but
still attached until the helper explicitly destroys it.

## Control association

The DDX build uses the default OnInitDialog. The helper supplies
DoDataExchange in dialog slot 35 and binds the live OK button to
its own CWnd with DDX_Control (2302). During exchange and after
Create returns it checks the HWND, FromHandle (2864), GetDlgItem
(3092), GetDlgCtrlID (3089), the saved procedure and a custom
message through WindowProc. It destroys the dialog explicitly.

Both Windows 98 SE runtimes keep the original wrapper attached
through the start of WM_NCDESTROY. Calling the base WindowProc
detaches it before the override returns. After destruction the
control retains the original window procedure in its saved field.

## Repeating the checks

See [control containment](../probe-mfc42-container/README.md) for
both runtime versions and hashes. Use PowerShell from the checkout
with the x86 Visual Studio 2019 tools, Python and 86Box. Set $build
to an empty folder, $image to a Windows 98 SE disk, $box to 86Box,
$mfc to MFC42.DLL version 4.21.7022 and $work to a new private folder.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-modeless).Path
Push-Location $build
rust-dos-lock shared --name modeless-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
foreach ($edition in '421','win98se') {
    $files = @()
    if ($edition -eq '421') {
        $files += @('--put',"$mfc=C:\MFC42.DLL")
    }
    rust-dos-lock shared --name "modeless-$edition" -- python tools/guest_probe.py --kind windows --image $image --86box $box --put "$build/one.dll=C:\ONE.DLL" --put "$build/prb.exe=C:\PRB.EXE" @files --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 150 --work "$work/$edition" --out "$build/results-$edition.txt"
}
```

For the command and destruction variant, repeat in fresh folders
with $env:CL set to /DACTIONS during the build. Compare the logs to
actions-421.txt and actions-win98se.txt. For the initially empty dialog
and default commands, use /DDEFAULTS and compare defaults-421.txt and
defaults-win98se.txt. For the control variant use /DDDX and compare
ddx-421.txt and ddx-win98se.txt.

## Built-in replay

Use the same helper and ONE.DLL on an otherwise empty C drive.
Use the actions/check.plan.json plan instead for the ACTIONS build,
and append actions to the check.py arguments. For DEFAULTS, use
defaults/check.plan.json and append defaults. For DDX, use
ddx/check.plan.json and append ddx. The binaries' hashes
can differ with linker timestamps. If so, copy the plan and config
into a new folder and generate files.json there as described in
[the array probe](../probe-mfc42-uint-array/README.md), hashing
both prb.exe and one.dll.
Set $exe to the executable for that build, $runs to a private work
folder and $name to a unique label.

```powershell
New-Item -ItemType Directory $drive
Copy-Item "$build/prb.exe","$build/one.dll" $drive
rust-dos-lock shared --name modeless-run -- python fixtures/run.py "$src/check.plan.json" --setup voodoo3 --arg "installed=$drive" --exe $exe --work $runs --name $name --limit 120 --no-state-cache
```

Set $main and $fixed to the two run folders. Compare them using
fixtures/compare.py. The independent assertion checks the missing
export exit on main and the six successful cases on the new build.
In DDX mode it checks instead for an unbound button on main and
compares the new build with both native transcripts.

```powershell
rust-dos-lock shared --name modeless-check -- python "$src/check.py" $main $fixed
```
