# What a dialog's controls get when it opens

CDialog::OnInitDialog fills the dialog's list and combo boxes from a
resource of type 240, which a resource editor writes for the strings that
the author typed there. The helper's dialogs have such resources, and it
logs what the controls get, before and after each part.

- **The order.** WM_INITDIALOG reaches OnWndMsg, then a handler in the
  dialog's message map, and OnInitDialog when that calls Default. The
  stock OnInitDialog (4710) calls ExecuteDlgInit, then UpdateData(FALSE),
  so DoDataExchange finds the strings. Then it settles the help button.
- **ExecuteDlgInit.** 2718 takes the data and 2719 the resource's name.
  OnInitDialog gives the data at byte 80 of the object if that isn't 0,
  else the name at byte 68. Each entry has a control's ID and a message in
  16 bits each, the data's size in 32, and the data. An ID of 0 ends them.
  - 401h and 403h, the messages' numbers in 16-bit Windows, become
    LB_ADDSTRING (180h) and CB_ADDSTRING (143h), which are also sent as
    they are. The control gets them with 0 and the data's address,
    whatever kind it is. One that isn't there is passed over, and sorted
    lists sort.
  - 1234h becomes CBEM_INSERTITEM (401h) with a COMBOBOXEXITEM: the mask
    is CBEIF_TEXT, the item is -1, and the text is the data. MFC42 4.21
    passes over it, as both do over other messages.
  - A message that returns -1 ends it: the method returns 0.
  - Otherwise, without data too, each child of the window gets
    WM_INITIALUPDATE (364h), and the method returns 1. Children of
    children get none.
- **A failure** of ExecuteDlgInit or of the exchange ends the dialog with
  -1, and OnInitDialog returns 0.
- **The help button.** A control with the ID E146h (ID_HELP) is shown if
  the program has a handler for that command, and hidden otherwise. The
  thread's main window is asked first, with OnCmdMsg and a place for the
  handler, then the application.

An extended combo box's own CB_ADDSTRING returns 0 and adds nothing.
USER32's controls answer the 401h that 1234h brings them: a list box adds
an item and returns 0, and a combo box returns -1, which ends the dialog.

`src/win32/mfc42/dialog_init.rs` does this with 6.00's messages. The test
`mfc42_on_init_dialog_fills_lists_from_the_dialogs_resource` covers a combo
box and a list box.

## Running it

The [reference runtimes](../probe-mfc42-container/README.md) are MFC42
6.00.8447.0 of Windows 98 SE (`results-win98se.txt`) and the 4.21.7022
that Combat Flight Simulator installs (`results-421.txt`).

Use PowerShell with the x86 Visual Studio 2022 tools from the checkout.
Set $build to an empty private folder, $image to a Windows 98 SE image,
$box to the 86Box executable and $work to a fresh work path.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-dialog-init).Path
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

- The built-in extended combo box is a window without behaviour: it gets
  the messages, but has no item afterwards.
- The built-in list and combo boxes return 0 for 401h and add nothing, so
  the dialog with 1234h for them stays open and gets the string after it.
  No program is known to have such a resource.
