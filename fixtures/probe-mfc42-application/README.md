# The application's and the thread's methods

A program's CWinApp keeps most of these methods in its virtual table, so
MFC42 calls them itself: for each idle message, for each message of a
dialog, and at the end of a thread. The helper gives each method's slot,
calls the stock methods, and then puts overrides in the slots.

- **IsIdleMessage (4079)** returns 0 for WM_PAINT and 118h (the caret's
  timer), and for WM_MOUSEMOVE and WM_NCMOUSEMOVE when neither the point
  nor the message differs from the last one. It keeps them at bytes 96 and
  104 of the object. Every other message returns 1.
- **ProcessMessageFilter (5300)** gets every message that IsDialogMessage
  and CallMsgFilter see, through a WH_MSGFILTER hook. The hook is there
  only if the module state's m_bDLL is 0 when AfxWinMain starts. The stock
  method takes a message only for code 0, a key message, and an
  m_pActiveWnd that is enabled: PreTranslateMessage's result is its own.
  F1 isn't special, with a plain main window or one whose IsFrameWnd is
  true.
- **GetMainWnd (3346)** returns m_pActiveWnd, else m_pMainWnd, else the
  object of the thread's active window.
- **Delete (2396)** calls the virtual destructor with 1 if m_bAutoDelete
  is set.
- **DoWaitCursor (2554)** adds its argument to a count at byte 164, which
  stays at 0 or more. A positive count shows the hourglass, and the first
  one keeps the old cursor at byte 168. At 0 the old cursor comes back.
  BeginWaitCursor (1669) and EndWaitCursor (2652) of any object call it
  with 1 and -1 on the application.
- **WinHelp (6376)** sends WM_CANCELMODE to the window and its descendants
  that have objects, then to its top-level window and that one's, then to
  the window with the capture, with the wait cursor on. The application's
  (6375) does so for the main window.
- **Documents.** Without a document manager or a list of recent files,
  SaveAllModified (5731) returns 1, OnDDECommand (4486) 0, and
  AddToRecentFileList (1089) does nothing.
- **ProcessWndProcException (5302)** returns -1 for WM_CREATE. For
  WM_PAINT it validates the window and returns 0. Otherwise it calls the
  exception's ReportError with type 10h and the text F108h, or F109h for a
  WM_COMMAND without a control. It then returns 1 for WM_COMMAND and 0 for
  the others.

OpenDocumentFile (5199) isn't called: without a document manager MFC reads
through a null pointer.

## Running it

The [reference runtimes](../probe-mfc42-container/README.md) are MFC42
6.00.8447.0 of Windows 98 SE (`results-win98se.txt`) and the 4.21.7022
that Combat Flight Simulator installs (`results-421.txt`). Their lines are
the same after the first.

Use PowerShell with the x86 Visual Studio 2022 tools from the checkout.
Set $build to an empty private folder, $image to a Windows 98 SE image,
$box to the 86Box executable and $work to a fresh work path.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-application).Path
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
