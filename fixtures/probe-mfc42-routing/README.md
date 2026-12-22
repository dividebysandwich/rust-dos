# Command routing and message reflection in MFC42

Combat Flight Simulator (WWII Europe Series, English CD) builds its
pages from modeless dialogs with subclassed controls. The program calls
MFC42 methods as ordinals and overrides their virtual slots. The helper
does the same with a derived CDialog, CWnd controls and a CWinApp, and
writes each override that runs, its arguments and its result.

- **CDialog::OnCmdMsg (4425).** The dialog's own maps come first. A
  command with code 0 or -1 and an ID from 8000h to EFFFh that they lack
  goes to the parent or owner and then to the application. IDs 7FFFh,
  F000h and FFFFh, and code 1, stay in the dialog.
- **CWnd::OnCommand (4441).** A control's notification goes to its
  OnChildNotify, then to the virtual OnCmdMsg. ID 0 stops after the
  first. A menu command first asks OnCmdMsg with code -1, whose answers
  are in ../probe-mfc42-commands. A reflected entry of the control is found without
  a call to the control's OnCmdMsg override.
- **WM_CTLCOLOR, OnCtlColor (4480 and 4476).** The control's
  ON_WM_CTLCOLOR_REFLECT entry runs before the parent's brush is used. A
  null brush from it leaves the choice to the parent. An entry for the
  Win32 message itself, such as WM_CTLCOLOREDIT, wins over the parent's
  ON_WM_CTLCOLOR, also from a base class's map.
- **WM_DRAWITEM, WM_MEASUREITEM, WM_COMPAREITEM and WM_DELETEITEM.** The
  parent offers each to the control, whatever its CtlType, in a dialog and
  in a plain window alike. A menu's draw request isn't offered.
  WM_COMPAREITEM returns the control's own result, the others return 1.
- **OnChildNotify of the stock controls.** CComboBox (4398) calls
  DrawItem, MeasureItem, CompareItem and DeleteItem in slots 48 to 51.
  CListBox (4401) and CDragListBox (4399) add VKeyToItem and CharToItem in
  slots 52 and 53. CHeaderCtrl (4400), CListCtrl (4402), CStatusBarCtrl
  (4405) and CTabCtrl (4406) call DrawItem alone. All of them search the
  control's map for a reflected color. The stock item methods do nothing,
  and CompareItem returns 0.
- **Message map signatures** 13, 18, 32, 33, 35 and 42: the arguments
  that the handler gets and what the sender gets back.
- **CWinApp's map (4274, and GetMessageMap, 3401)** has ID_APP_EXIT
  (E141h), whose OnAppExit (4357) sends WM_CLOSE to the main window, and
  the recent files, E110h to E11Fh. A command that the dialog and its
  owner lack ends there.
- **PostNcDestroy (slot 43)** runs after WM_NCDESTROY, when m_hWnd is 0.
- **A modal dialog** is a permanent window by the time OnInitDialog
  runs, and gets private messages, commands and its end the same way.

## Running it

Both [reference runtimes](../probe-mfc42-container/README.md) gave the
same lines after the module's path: MFC42 6.00.8447.0 of Windows 98 SE
(`results-win98se.txt`) and the 4.21.7022 that the game installs
(`results-421.txt`).

Use PowerShell with the x86 Visual Studio 2022 tools from the checkout.
Set $build to an empty private folder, $image to a Windows 98 SE image,
$box to the 86Box executable and $work to a fresh work path.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-routing).Path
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

Every line after the first is the same as in `results-win98se.txt`, but
for the recent files (E110h to E11Fh, 4862 and 5130). The built-in
CWinApp has no such list, so its map lacks the two entries, and four
queries find no handler.
