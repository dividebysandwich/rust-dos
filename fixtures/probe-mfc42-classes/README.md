# MFC42's class descriptors and CCmdTarget's methods for OLE

Combat Flight Simulator (WWII Europe Series) derives its windows and
documents from MFC42's classes. Its import table names CCmdTarget's
virtual methods for OLE and the runtime classes of the controls and the
GDI objects by ordinal. The built-in MFC42 had neither.

`prb.c` runs inside `AfxWinMain`, in InitInstance, and logs:

- each class accessor (GetRuntimeClass): the name, the size and the
  schema, whether the class has a factory, whether the descriptor is the
  one exported by ordinal, and the names of its bases;
- what the factories that exist make;
- the slots of a CCmdTarget's, a CWnd's, a CDialog's and a CWinApp's
  virtual table that hold each function ("2976@13" is ordinal 2976 in
  slot 13);
- the five maps, and what each of the other methods returns;
- the fields that the constructors of CCmdTarget, CWnd, CDialog and
  CWinApp set, in memory that held a pattern before, and those of the
  objects that CWnd::FromHandle and AfxBeginThread return and of
  CWnd::wndTop and its like (6377 to 6380);
- what OnFinalRelease (4622, 4627) calls, with a table whose destructor,
  PostNcDestroy and DestroyWindow are the probe's own;
- the last error that a class's own GetErrorMessage sees when
  CException::ReportError (5651) calls it.

`results-win98se.txt` is from the system's MFC42 6.00.8447 and
`results-421.txt` from the 4.21.7022 that the game installs, both on
Windows 98 SE in 86Box.

## What Windows does

- The accessor returns the exported descriptor. Only CGdiObject and CWnd
  have a factory. CCheckListBox derives from CListBox, the GDI classes
  from CGdiObject, the other controls from CWnd.
- GetCommandMap, GetDispatchMap, GetConnectionMap, GetInterfaceMap and
  GetEventSinkMap return a map whose first word is a function that gives
  the base's map, and whose second points at the entries. CCmdTarget's
  have no base (the function returns 0) and no entries, but for the
  interface map: IDispatch at offset 16.
- The entry that ends a list isn't all zeros, except in the command map.
  The first word is 0, and in the interface and connection maps the
  second is -1, as are the second and seventh in the dispatch and event
  sink maps, and the ninth and tenth in the event sink map.
- The dispatch map's third and fourth word and the event sink map's third
  point at words that are -1. In 4.21 the dispatch map's fourth word is 0.
- IsInvokeAllowed and OnCreateAggregates return 1. GetDispatchIID,
  GetTypeInfoCount, GetTypeLibCache, GetInterfaceHook,
  GetExtraConnectionPoints and GetConnectionHook return 0, and
  GetDispatchIID leaves the ID it was given. GetTypeLib returns 80029C4Ah
  (TYPE_E_CANTLOADLIBRARY) and leaves the pointer.
- CCmdTarget::OnFinalRelease calls the destructor in slot 1 with the
  flag 1. CWnd's calls DestroyWindow (slot 24) with a window, and
  PostNcDestroy (slot 43) without one.
- CWnd::SetOccDialogInfo returns 0. CDialog's keeps its argument at
  offset 92 and returns 1.
- CWnd::OnAmbientProperty faults without the control's site, and with one
  that is all zeros, whatever the property. The log's address, FFFFFFFFh,
  doesn't tell what it reads. The built-in MFC42 has no ActiveX controls
  and so makes no site: there the method returns FALSE. Its arguments are
  those of `CWnd::OnAmbientProperty` in Microsoft's MFC reference.
- CCmdTarget's constructor sets one reference at offset 4, 1 at offset 20
  and the module state (1168) at offset 28. The fields at 8, 12, 16 (the
  IDispatch) and 24 are 0. CWnd's, CDialog's and CWinApp's do the same,
  and the objects that MFC makes itself have the same fields. Only those
  of 6377 to 6380 have another pointer at 28, which isn't the state that
  1168 returns.
- GetErrorMessage sees the last error that the program had when it called
  ReportError, with the string ID 0 and with others.

6.00 and 4.21 differ in which slots share a function (6.00 has one
function for all that return 0 with the same arguments), in the dispatch
map's fourth word, and in the words after the end of a list, which aren't
part of it.

## What the built-in Windows does differently

- The runtime has no version resource, so there is no version line.
- Each function has a stub of its own. A line of slots names a function
  only where the table has that stub, not at every slot that shares it
  in 6.00.
- The words after the end of a list are others.
- OnAmbientProperty returns 0 and leaves the value, where Windows faults
  without a site and with one of zeros.
- The built-in has one module state, so 6377 to 6380 have it too.
- MFC has a string F108h, which the built-in doesn't, so ReportError's
  box for that ID is empty.
- Slot 1 of the stock tables is empty, so the last release of a CCmdTarget
  or CWinApp that has no destructor of its own does nothing. The probe
  doesn't log this.
- PostNcDestroy (5241) is in slot 43 only. Slot 22 has the same function
  in Windows, and a stub of its own here (5277).

## Running it

Build with `build.cmd` in an empty folder, from an x86 developer command
prompt of Visual Studio 2022. Then, for Windows 98 SE in 86Box:

```sh
python tools/guest_probe.py --kind windows --image IMAGE --86box 86BOX \
    --put "BUILD/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' \
    --log 'C:\PRB.TXT' --done done --timeout 180 --work WORK \
    --out BUILD/results-win98se.txt
```

Add `--put "MFC42=C:\MFC42.DLL"` for the other runtime.

`check.plan.json` runs `prb.exe` on the built-in Windows, from a folder
with only that file (`--arg installed=DIR`). `overlay-C/PRB.TXT` of the
run should equal `results-win98se.txt`, but for the differences above. A
rebuilt `prb.exe` needs its own hash in `files.json`.
