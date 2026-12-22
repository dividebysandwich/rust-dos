# CCheckListBox, CButton::Create and CScrollBar

A check list box draws a check in front of each item of an owner-draw list
box. The helper puts its exported methods in the table of a class of its
own, as a program's derived class does, and logs the list box messages
that reach the window's former procedure.

- **An item's data** points at a block with the check, whether the item is
  enabled, and the program's own data. MFC makes it at the first SetCheck
  (5890), Enable (2615) or LB_SETITEMDATA. GetCheck (2937) returns 0 and
  IsEnabled (4060) 1 without one. SetCheck keeps any value, and does
  nothing for an item that doesn't exist.
- **The program's own data** is all that it sees: in LB_GETITEMDATA and in
  the structures that DrawItem, MeasureItem, CompareItem and DeleteItem
  get. In a list without strings, the added value is that data.
  LB_FINDSTRING and LB_SELECTSTRING compare it. LB_FINDSTRINGEXACT does so
  too, but finds nothing in a sorted list. LB_GETTEXT gives the block's
  address.
- **A click** first takes the focus. On a disabled item it does nothing
  more, but a double click on its text reaches the list box. On the 13
  pixels of the check, styles 0 and BS_AUTOCHECKBOX switch between 0 and
  1, and BS_AUTO3STATE goes through 0, 1 and 2. The parent gets WM_COMMAND
  with code 40 before LBN_SELCHANGE. A double click sends LBN_DBLCLK
  first. Other styles change nothing.
- **Several selected items.** A click on the check of a selected item
  leaves the selection alone. With LBS_EXTENDEDSEL, all selected and
  enabled items get its new state (6.00 only: 4.21 selects the item, and
  changes only that one). The space bar does the same for the caret's
  item. With LBS_MULTIPLESEL, the space bar changes only the caret's item,
  if it is selected, and also its selection.
- **Heights.** An item is at least 12 pixels high, and in a list with
  LBS_OWNERDRAWFIXED and LBS_HASSTRINGS at least as high as the font.
  LB_SETITEMHEIGHT raises a smaller height. WM_CREATE and WM_SETFONT set
  the least height. MeasureItem gets it as the height to start from.
- **The check** is an 11 by 11 square, 1 pixel from the left and (height -
  9) / 2 from the top. OnGetCheckPosition (4644) can move it. It is drawn
  before DrawItem, which gets the rectangle to its right, and not for a
  change of the focus alone. State 2 has a gray tick on a gray ground.
- **DrawItem (2576)** draws the text in the vertical center, in the gray
  color if the item or the list is disabled. A disabled item that is
  selected isn't highlighted. The check's part has the same ground.
- **CButton::Create (2078)** makes a BUTTON window with the caption,
  style, place, parent and ID. ~CScrollBar (783) destroys the window.

With 6.00's own constructor (288) and Create (2079), the helper also lists
the class's slots and message map. The built-in MFC42 doesn't have these
two, so that part is missing there.

## Running it

The [reference runtimes](../probe-mfc42-container/README.md) are MFC42
6.00.8447.0 of Windows 98 SE (`results-win98se.txt`) and the 4.21.7022
that Combat Flight Simulator installs (`results-421.txt`). They differ in
the clicks with LBS_EXTENDEDSEL and in which empty methods share code.

Use PowerShell with the x86 Visual Studio 2022 tools from the checkout.
Set $build to an empty private folder, $image to a Windows 98 SE image,
$box to the 86Box executable and $work to a fresh work path.

```powershell
$src = (Resolve-Path fixtures/probe-mfc42-check-list).Path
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
