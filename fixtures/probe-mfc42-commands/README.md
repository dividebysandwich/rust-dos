# Commands, updates and reflected messages in MFC42

The helper subclasses a window, its control and the control's own child
with CWnd objects whose maps and overrides write what runs. It extends
../probe-mfc42-routing with the cases that one leaves open.

- **OnChildNotify (4407)** looks for WM_DRAWITEM, WM_MEASUREITEM,
  WM_DELETEITEM, WM_COMPAREITEM, WM_CHARTOITEM, WM_VKEYTOITEM,
  WM_HSCROLL, WM_VSCROLL and WM_PARENTNOTIFY in the control's map with
  BC00h added. It returns 1 if the map has it, and stores the handler's
  result. An `_EX` handler of a reflected WM_COMMAND says itself whether
  it took it, and the result is then 1.
- **From the parent**, WM_CHARTOITEM and WM_VKEYTOITEM pass on the
  control's result. If the control declines, or there is none, the
  window's own procedure gets the message. WM_HSCROLL, WM_VSCROLL and
  WM_PARENTNOTIFY then still return 0, and the two for keys what the
  procedure returned. WM_PARENTNOTIFY is offered only for WM_CREATE and
  WM_DESTROY.
- **CListBox::VKeyToItem (6366) and CharToItem (1771)** ignore their
  arguments. They give the list's window the message that the thread is
  handling and return the result, which is -1 for a list box of USER32's,
  so a key moves the selection. The object can be subclassed or only
  attached (1651).
- **The message passed on** by those methods, by Default (2379), by
  OnDestroy (6453) and by WindowProc (6374) called with a scrolling, key,
  parent-notify, color, measure, delete, compare or draw message is the
  thread's innermost one, whichever object got it and whatever arguments
  the call has. Outside a message it is one of zeros. So do WM_DESTROY,
  and in a dialog WM_SETFONT and WM_INITDIALOG. WM_SETFOCUS,
  WM_SYSCOMMAND, WM_USER+60, and a CWnd's WM_SETFONT and WM_INITDIALOG go
  to the window with the call's arguments.
- **A control that is offered** something in such a call is the one that
  the call's arguments name, and it gets the thread's message too. The
  method called decides whether there is a pointer for a result: the key,
  color and compare messages have one. WM_NOTIFY, by WindowProc or by
  OnNotify (4837), does the same with a pointer. WM_COMMAND also offers
  the control the thread's message, but the window's own procedure then
  gets the call's WM_COMMAND.
- **An object that is only attached (1651)** passes messages to
  DefWindowProc. The window's class procedure doesn't see them.
- **WM_MEASUREITEM** finds the control by MEASUREITEMSTRUCT's CtlID,
  whatever wParam says. With one ID on several windows, a descendant of
  the first direct child with it wins, then that child, then a descendant
  of another child. Windows without an object don't count, and a second
  direct child with the ID is never found.
- **ODT_MENU** keeps WM_DRAWITEM and WM_MEASUREITEM from the control.
  WM_DELETEITEM and WM_COMPAREITEM go by the window handle alone.
- **ON_COMMAND_EX (signature 2)** gets the ID, and OnCmdMsg returns its
  result as it is.
- **A menu command's update.** OnCmdMsg gets code -1 and a CCmdUI with
  the ID and zeros. The handlers have signature 44, or 45 with the ID.
  A handler, or an OnCmdMsg override, that disables it ends the command:
  the handler doesn't run and WM_COMMAND returns 1. Setting
  m_bContinueRouting makes OnCmdMsg return 0, and OnCmdMsg clears it. A
  control's command asks for no update.
- **UpdateData (6334)** clears the last error, then calls DoDataExchange
  (slot 35, stock 2502 in CWnd and CDialog, which does nothing). It
  returns 1, or 0 after CDataExchange::Fail (2737), and leaves the error
  that the exchange set.
- **During UpdateData (6334)** a notification of the window's own controls
  is dropped: neither the control nor OnCmdMsg sees it, and WM_COMMAND
  returns 1. Menu commands and other windows' notifications run. During an
  exchange inside another one, only the inner window's notifications are
  dropped.
- **CDialog::OnCmdMsg (4425)** goes to the owner if that has an object,
  then to the object of the current thread: the application's on the
  main thread and on a thread of CreateThread, and the one that
  AfxBeginThread returned on its worker.

## Running it

Both [reference runtimes](../probe-mfc42-container/README.md) gave the
same lines after the module's path: MFC42 6.00.8447.0 of Windows 98 SE
(`results-win98se.txt`) and the 4.21.7022 that the game installs
(`results-421.txt`).

Use PowerShell with the x86 Visual Studio 2022 tools from the checkout.
Set $build to an empty private folder, $image to a Windows 98 SE image,
$box to the 86Box executable and $work to a fresh work path.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-commands).Path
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
