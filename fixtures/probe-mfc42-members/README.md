# CWnd, CComboBox and drawing members that Combat Flight Simulator uses

The helper calls each function by ordinal, with last error set to 4242
before the call, and checks that the stack stays balanced.

- CWnd::ModifyStyle (4284): the style messages, the frame change through
  SetWindowPos and the result, 0 when the style stays the same.
- CWnd::IsWindowEnabled (4123) and CWnd::GetWindowText (3873). USER32's
  own GetWindowTextA is called beside it, for windows of the program and
  of another process, with sizes up to 10005h.
  - It takes the size's low word: 10005h is 5 and -1 is FFFFh.
  - It writes a NUL at the start, then sends the program's own window
    WM_GETTEXT, with a size of 0 too. A window procedure that answers
    without a NUL gets none added, whether it returns 0 or 1. WM_GETTEXT
    itself writes nothing with a size of 0.
  - For a window that is gone it writes a NUL, unless the size is 0.
- InternalGetWindowText fails with ERROR_CALL_NOT_IMPLEMENTED and leaves
  the buffer alone.
- CComboBox::GetLBText into a CString (3317).
- The CPen constructor (472) and CDC's SelectObject for brushes (5787),
  pens (5788) and fonts (5789), and SelectStockObject (5794). Each
  selects on both the output and the attribute DC and clears last error,
  a null object and an unknown stock object included.
- CDC::SetBkColor and SetTextColor on both DCs.
- The destructors of CComboBox (616), CEdit (656), CSpinButtonCtrl (793),
  CStatic (795), CButton (609), CListBox (692) and CAnimateCtrl (602, the
  name in its class record): the window is destroyed, m_hWnd cleared and
  last error 0. With no window attached, last error stays.

## Running it

Both [reference runtimes](../probe-mfc42-container/README.md) gave the
same lines after the module's path: MFC42 6.00.8447.0 of Windows 98 SE
(`results-win98se.txt`) and the 4.21.7022 that the game installs
(`results-421.txt`).

Use PowerShell with the x86 Visual Studio 2022 tools from the checkout.
Set $build to an empty private folder, $image to a Windows 98 SE image,
$box to the 86Box executable and $work to a fresh work path.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-members).Path
Push-Location $build
rust-dos-lock shared --name mfc-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
$files = @(Get-ChildItem "$build/*.dll" | ForEach-Object { '--put', "$_=C:\$($_.Name)" })
rust-dos-lock shared --name mfc-reference -- python tools/guest_probe.py --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" @files --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --timeout 150 --work $work --out "$build/results-win98se.txt"
```

For the game's runtime, add `--put` for it at `C:\MFC42.DLL` and use
fresh work and output paths.

## Built-in comparison

Set $drive to a folder that holds only prb.exe and any DLLs built with
it, $exe to the emulator and $runs to a private output folder. The link
time changes the hashes, so pin the rebuilt files in a private copy.

```powershell
$check = "$runs/check"
New-Item -ItemType Directory -Force $check
Copy-Item "$src/check.plan.json","$src/voodoo3.conf" $check
python -c "from pathlib import Path; import xxhash,json; p=Path(r'$drive'); Path(r'$check/files.json').write_text(json.dumps({'args': {'installed': {f.name:xxhash.xxh3_128_hexdigest(f.read_bytes()) for f in p.iterdir()}}},indent=2)+'\n')"
rust-dos-lock shared --name mfc-check -- python fixtures/run.py "$check/check.plan.json" --setup voodoo3 --arg "installed=$drive" --exe $exe --work $runs --name $name --limit 120 --no-state-cache
Get-ChildItem "$runs/$name" -Recurse -Filter prb.txt | Get-Content
```

Every line after the first is the same as in `results-win98se.txt`.
