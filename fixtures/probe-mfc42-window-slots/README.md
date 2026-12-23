# The virtual slots of MFC42's CWnd and CDialog

A program's own window class overrides some of these methods and keeps
the stock ones in the other slots, so MFC42's own calls reach both. The
helper first gives the slot of each exported method, then calls the stock
methods directly, and then writes the order in which MFC42 calls the
overrides of a subclassed window, its child and a modal dialog.

- **WindowProc (6374, slot 40)** calls OnWndMsg (5163, slot 41), and
  DefWindowProc (2385, slot 42) if that returns 0. The stock DefWindowProc
  runs the window's former procedure, or returns 0 without a window.
- **OnWndMsg** stores a result only for a message that a map has. MFC's
  own handlers run inside it and call DefWindowProc: of WM_SETFONT and
  WM_INITDIALOG in a dialog, of WM_DESTROY, and of WM_NCDESTROY, which
  then detaches the object and calls PostNcDestroy.
- **Creation.** CreateEx (2152) asks PreCreateWindow (5261, slot 25),
  which fills in the class name AfxWnd42 for a window without one. The
  object gets its window before the first message: PreSubclassWindow
  (5277, slot 22) runs with m_hWnd set, then WM_NCCREATE arrives. If
  PreCreateWindow refuses, or no window comes, PostNcDestroy runs and the
  result is 0.
- **A dialog**, modal or not, starts in the same way. WM_SETFONT calls
  OnSetFont (4998) and WM_INITDIALOG PreInitDialog (5265), both before
  DefWindowProc. OnInitDialog runs inside that. After OnWndMsg has
  returned, a hidden dialog that WM_INITDIALOG didn't move asks
  CheckAutoCenter (1775), wherever it is, if it has no owner or the owner
  is then disabled. DoModal disables the owner, so a modal one asks and a
  modeless one usually doesn't. That reads the template that Create got,
  and returns 1 only for one at 0, 0 without DS_CENTER, DS_CENTERMOUSE or
  DS_ABSALIGN, and CenterWindow then places the dialog. A modal dialog's
  end is EndModalLoop (2648), ContinueModal (2055), then the window's own.
- **CenterWindow (1768)** of a top-level window centers it over the
  argument, or without one over its owner, if that is visible and not
  minimized. Otherwise it uses the work area. The window stays inside the
  work area.
- **A dialog's owner** without a parent is the thread's main window, or
  its active window if m_pMainWnd is null. A child window stands for its
  top-level one. DoModal then takes that window's last active popup as the
  owner, and disables both. With a parent given, the popup doesn't matter.
- **A dialog that doesn't come**, because its own or a control's class is
  missing or a hook refuses it, runs PostNcDestroy once. Create returns 0
  and DoModal -1, with m_nFlags' bit 10h still set. The object can be used
  again.
- **The former procedure** (GetSuperWndProcAddr, 3798) is replaced each
  time the object creates a window. SubclassWindow keeps one that is
  there.
- **PreSubclassWindow** can create another object's window. Both objects
  get theirs. DDX_Control (2302) calls it for the control's object.
- **OnNcDestroy (4809)** calls Default and takes the window from the
  object. Called outside a message, it leaves the window alive with its
  former procedure. If the object is the thread's m_pMainWnd or
  m_pActiveWnd, that becomes 0, and the end of the main window posts
  WM_QUIT. In a DLL it doesn't: the module state's byte at 20, m_bDLL, is
  1 at the start, and the probe clears it itself. (LEGO Island's
  CONFIG.EXE and Combat Flight Simulator write this byte too, right after
  a call of AfxGetModuleState, 1168: read in a disassembly of the two
  files, so not in the results.) A modal dialog as the main window posts
  WM_QUIT too.
- **EndModalLoop** alone ends DoModal, with its result. Its owner stays
  disabled until the loop ends, also for a call in OnInitDialog. A
  modeless dialog's EndDialog calls it as well.
- **A dialog ended twice.** DoModal returns m_nModalResult (byte 48), which
  EndModalLoop stores. EndDialog (2645) calls the virtual EndModalLoop only
  while m_nFlags has bit 8 or 10h. So of two calls in OnInitDialog, which
  runs before the loop sets bit 8, the first gives the result, and in the
  loop the last one does.
- **WM_QUIT** ends DoModal with -1. The program's own loop still gets one,
  with the code 0, and the owner is enabled again. USER32's DialogBox and
  MessageBox end too, but keep the code and leave the owner disabled (see
  also [probe-win16-modal-quit](../probe-win16-modal-quit/README.md)).
- **PreTranslateMessage** of a modal dialog is asked for a message posted
  to it.
- **OnNotify (4837, slot 33)** offers the thread's message to the control
  that hwndFrom names, then to the virtual OnCmdMsg with the control's own
  ID, code 4E0000h plus the low word of the notification's, and a pointer
  to the result and the header. A null hwndFrom ends it. An `_EX` handler
  that returns 0 passes the notification on, and the sender then gets 0.
  During the window's UpdateData it returns 1 and calls nothing.
- **OnParentNotify (4881)** offers the current message to the child.
- **CalcWindowRect (1727)** is AdjustWindowRectEx with the window's
  styles. Kind 0 leaves out WS_EX_CLIENTEDGE.
- **CDialog::PreTranslateMessage (5280)** gives the messages 100h to 108h
  and 200h to 209h to IsDialogMessage (4047). WM_MOUSEWHEEL and the
  others return 0.
- **OnToolHitTest (5065)** returns the ID of the visible child at the
  point, disabled or not, or -1. A child with ID FFFFh is left out. A
  TOOLINFO of the old size or more gets the window, the child's handle,
  TTF_IDISHWND, the text -1, and for a child that isn't a button
  TTF_CENTERTIP and TTF_NOTBUTTON.
- **ContinueModal** returns m_nFlags' bit 10h. The other stock methods
  return constants: IsFrameWnd (4078) and GetScrollBarCtrl (3749) 0,
  CWnd's CheckAutoCenter (1776) 1.

## Running it

The [reference runtimes](../probe-mfc42-container/README.md) are MFC42
6.00.8447.0 of Windows 98 SE (`results-win98se.txt`) and the 4.21.7022
that the game installs (`results-421.txt`). rust-dos follows 6.00. 4.21
differs in these lines:

- After a notification, IsDialogMessage and CDialog's PreTranslateMessage
  the last error is 0, where 6.00 leaves the value that the probe's
  overrides set.
- OnToolHitTest leaves a TOOLINFO of 40 bytes, comctl32 4.0's size, alone.

Use PowerShell with the x86 Visual Studio 2022 tools from the checkout.
Set $build to an empty private folder, $image to a Windows 98 SE image,
$box to the 86Box executable and $work to a fresh work path.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-window-slots).Path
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

- The virtual ContinueModal isn't asked at the end of the modal loop,
  which is USER32's.
- The opening dialogs get no message 400h (DM_GETDEFID, issue #4961).
- A template without a FONT line gets no WM_SETFONT (templates 102, 103
  and 107, issue #4963).
- The desktop is 800 by 600 and has no taskbar, so three positions differ.
- After a modal dialog without a main window, the window that was active
  before is active again.
- A shown dialog asks its own OnChildNotify for its color (message 136h).
- DialogBox and MessageBox leave the last error alone when WM_QUIT ends
  them, and so does the call that DDX_Control makes. Windows changes it.
- A modal dialog's PreTranslateMessage isn't asked, for the same reason
  (issue #4967, the line "PreTranslateMessage asked").
- For IsDialogMessage with WM_USER+7, the button gets F7h (BM_SETIMAGE) on
  Windows and 407h here. With WM_PAINT, only the button here asks its
  parent for a color. Both windows are hidden.
- An EDIT window made with a text sends its parent EN_UPDATE and EN_CHANGE
  on Windows 98 (issue #4969).
- A hook that the program sets later and that refuses a dialog runs before
  MFC's on Windows, which seems to stay for the next creation. Here each
  creation sets MFC's hook again, as the newest, so PreSubclassWindow
  runs, PostNcDestroy doesn't, and the last error is 0. The results are
  the same.

The stock tables have nothing in the slots 1 to 4 (CObject's destructor
and serialization), 29, 36 and 37.
