# CImageList and CListCtrl in MFC42

Combat Flight Simulator (WWII Europe Series) fills its list views with
CListCtrl's methods and gives them image lists that CImageList objects
have. The built-in MFC42 had neither.

`prb.c` runs inside `AfxWinMain`, in InitInstance, with functions called
by ordinal, and logs what each returns and the last error it leaves (4242
before each call):

- CImageList's constructor (384), class, Attach (1642), FromHandle (2862)
  and destructor (686), with one and two objects for one image list;
- the message map that CListCtrl's GetMessageMap (3370) returns;
- the messages that InsertColumn (3996), InsertItem (3998), SetItem
  (6007) and GetItemData (3286) send, to a window that records them and
  to a real list view, subclassed by the object or only attached;
- which image lists are left after a list view with three of them goes,
  through DestroyWindow and through CListCtrl's destructor (693): image
  lists that CImageList objects have, and bare ones, with and without
  LVS_SHAREIMAGELISTS, and for a plain CWnd.

`results-win98se.txt` is from the system's MFC42 6.00.8447 and
`results-421.txt` from the 4.21.7022 that the game installs, both on
Windows 98 SE in 86Box.

## What Windows does

- **CImageList** has 8 bytes: its table and the handle at 4. Its class
  (1846, accessor 3634) has a factory and CObject as its base.
- **Attach** of 0 returns 0 and changes nothing. Any other value is
  taken, also one that is no image list and by an object that has one
  already: the first handle stays mapped to the object. It clears the
  last error.
- **FromHandle** returns the object that has the handle, and otherwise
  makes a temporary one, which later calls return with its handle set
  again. OnIdle(1) drops it and leaves the image list. Its class is
  CTempImageList in 6.00 and CImageList in 4.21.
- **The destructor** destroys the image list, also when a newer object
  has the handle, and takes the newer one's entry out of the map. The
  object keeps CObject's table. Without a handle it leaves the last
  error alone.
- **The message map** has CWnd's as its base and one entry, for
  WM_NCDESTROY.
- **At WM_NCDESTROY** the control is asked for its image lists 0, 1 and
  2 (LVM_GETIMAGELIST), and each one that a permanent CImageList has is
  taken away (LVM_SETIMAGELIST with 0). So those stay when the control
  goes. Bare ones and those of temporary objects go with it, unless the
  control has LVS_SHAREIMAGELISTS. A plain CWnd's list view takes all of
  them with it. The destructor does the same as DestroyWindow.
- **InsertColumn** sends the format and the text, and the width and the
  subitem when they aren't -1.
- **InsertItem** takes the mask, item, text, state, state mask, image and
  data, and **SetItem** the item, subitem, mask, text, image, state,
  state mask and data.
- **GetItemData** asks with a structure of zeros and returns the data in
  it, whatever the message returned.

6.00 and 4.21 differ in the class of a temporary object, and in the last
error after a window procedure that sets one, which 4.21 clears.

## What the built-in Windows does differently

- A program written for 4.21 also gets 6.00's class for a temporary
  object, and 6.00's last error.

## Running it

Build with `build.cmd` in an empty folder, from an x86 developer command
prompt of Visual Studio 2022. Then, for Windows 98 SE in 86Box:

```sh
python tools/guest_probe.py --kind windows --image IMAGE --86box 86BOX \
    --put "BUILD/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' \
    --log 'C:\PRB.TXT' --done done --timeout 330 --work WORK \
    --out BUILD/results-win98se.txt
```

Add `--put "MFC42=C:\MFC42.DLL"` for the other runtime.

`check.plan.json` runs `prb.exe` on the built-in Windows, from a folder
with only that file (`--arg installed=DIR`). A rebuilt `prb.exe` needs
its own hash in `files.json`.
