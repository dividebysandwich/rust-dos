# The application's and the thread's methods

A program's CWinApp keeps most of these methods in its virtual table, and
MFC42 calls them there. The helper gives each method's slot, calls the
stock methods, and then puts overrides in the slots, for the message loop
too.

- **Fields.** The constructor sets m_nSafetyPoolSize (byte 188) to 200h.
  AfxWinMain then gives the program's name at byte 140, its path with
  .HLP at 144, and its name with .INI at 148.

- **IsIdleMessage (4079)** returns 0 for WM_PAINT and 118h (the caret's
  timer), and for WM_MOUSEMOVE and WM_NCMOUSEMOVE when neither the point
  nor the message differs from the last one. It keeps them at bytes 96 and
  104 of the object. Every other message returns 1. Run asks the virtual
  method after each message that it pumped. OnIdle runs with counts from 0
  until it returns 0, and starts again after a message for which the
  method returned 1.
- **ProcessMessageFilter (5300)** gets every message that IsDialogMessage
  and CallMsgFilter see, through a WH_MSGFILTER hook. The probe sets the
  module state's m_bDLL to 0 before AfxWinMain. MFC's code sets no hook
  with another value, which isn't measured, and nor is a menu. The stock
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
  one keeps the old cursor at byte 168. At 0 that cursor is set. The
  probe has no cursor by then, since 0 and -1 without a wait cursor set
  byte 168's too. That the program's cursor comes back is from the MFC
  Reference, CCmdTarget::EndWaitCursor.
  BeginWaitCursor (1669) and EndWaitCursor (2652) of any object call it
  with 1 and -1 on the application.
- **WinHelp (6376)** sends WM_CANCELMODE to the window and its descendants
  that have objects, then to its top-level window and that one's, then to
  the window with the capture, with the wait cursor on. The application's
  (6375) does so for the window that the thread's virtual GetMainWnd
  returns. USER32's WinHelp returns 1 for a help file that doesn't exist.
- **ExitInstance (2725)** returns the wParam of m_msgCur (byte 60). After
  Run's loop that is WM_QUIT's, and AfxWinMain returns it. A message that
  the program takes into m_msgCur itself counts, and one that it takes
  into another structure doesn't. The constructor sets the message (byte
  56) to 0 and leaves the wParam, and so does AfxWinMain: in memory that
  wasn't clear, the old value is the exit code if no message was pumped.
  The options that ExitInstance writes to the .INI file, according to the
  MFC Reference, aren't measured, and the built-in one writes none.
- **Documents.** Without a document manager or a list of recent files,
  SaveAllModified (5731) returns 1, OnDDECommand (4486) 0, and
  AddToRecentFileList (1089) does nothing.
- **ProcessWndProcException (5302)** returns -1 for WM_CREATE. For
  WM_PAINT it validates the window and returns 0. Otherwise it calls the
  exception's ReportError with type 10h and the text F108h, or F109h for a
  WM_COMMAND without a control. It then returns 1 for WM_COMMAND and 0 for
  the others.

OpenDocumentFile (5199) isn't called: without a document manager MFC's
code reads through a null pointer. The top-level window of an owned window
that isn't a popup, and a PreTranslateMessage that calls IsDialogMessage
itself, aren't measured, and nor is what OnUpdateRecentFileMenu (5130) and
OnOpenRecentFile (4862) do when a command reaches them.

## Running it

The [reference runtimes](../probe-mfc42-container/README.md) are MFC42
6.00.8447.0 of Windows 98 SE (`results-win98se.txt`) and the 4.21.7022
that Combat Flight Simulator installs (`results-421.txt`). Their lines are
the same after the first, but for the WM_FONTCHANGE (1Dh) that came at the
start of the message loop in the 4.21 run alone.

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

The lines after the first are the same as in `results-win98se.txt`, but for:

- The application's thread handle and ID (words 11 and 12) are 0, and the
  last cursor position starts where the cursor is, at 0, 0 instead of the
  middle of the screen.
- The hidden button gets messages of USER32's with other numbers: 102h
  for Dh, 407h for F7h, and no F4h.
- The two WM_KICKIDLE messages (36Ah) that wait on Windows when the message
  loop starts aren't there, nor is the WM_FONTCHANGE that comes in some
  runs.
- USER32's WinHelp returns 0 for a help file that doesn't exist. Windows
  starts its viewer, which then reports it.

Nothing in the built-in MFC42 calls ProcessWndProcException or
CWinThread::Delete yet, so a program's overrides of these two aren't
asked. ProcessWndProcException isn't measured with a CUserException or a
CMemoryException, for which MFC may choose something else than here.
