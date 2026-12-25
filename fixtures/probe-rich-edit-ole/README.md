# What a rich edit control gives an MFC program

MFC's CRichEditView sends EM_GETOLEINTERFACE, EM_SETOLECALLBACK,
EM_SETOPTIONS and EM_SETTARGETDEVICE to the control it makes, and calls
the IRichEditOle that it gets. Sydney 2000's readme viewer crashed on a
null pointer there (#5252). `richole.c` sends these messages to controls
of Rich Edit 1.0 (`RICHED32.DLL`, "RICHEDIT") and 2.0 (`RICHED20.DLL`,
"RichEdit20A"), each with and without ES_AUTOHSCROLL, and calls each
method of the interface for a text without objects. A call that faults is
logged as such.

`results-win98se-86box.txt` is its log on Windows 98 SE in 86Box, on the
standard machine of `docs/guest-probes.md`.

## Results

- EM_GETOLEINTERFACE answers 1 and gives the same pointer each time, with
  a reference for the caller beside the control's own. Rich Edit 1.0
  faults with a null lParam, and 2.0 answers 1.
- The calls about one object (GetObject, ConvertObject, SetLinkAvailable,
  SetDvaspect, HandsOffStorage, SaveCompleted) give E_INVALIDARG without
  objects, and SetHostNames, InPlaceDeactivate and ContextSensitiveHelp
  succeed. ActivateAs gives REGDB_E_CLASSNOTREG for classes that aren't
  registered, and E_INVALIDARG for two that are.
- GetClipboardData succeeds with a null pointer for an empty range.
- EM_SETOLECALLBACK releases the callback before and then takes a
  reference to the new one. The control releases it when it is destroyed,
  unless the program holds the interface then. 2.0 answers 0 to a null
  pointer and keeps the one it has.
- Rich Edit 1.0's interface can still be released after the control is
  gone. The probe doesn't call 2.0's then.
- EM_SETOPTIONS answers the options after it, and changes the styles that
  have their bits. An operation that doesn't exist changes nothing.
  EM_GETOPTIONS has the bits that the control was made with,
  ES_SELECTIONBAR and ES_SAVESEL included, and those of EM_SETREADONLY.
  A style that SetWindowLong adds isn't an option: the text stays
  editable with such an ES_READONLY.
- Adding ECO_AUTOHSCROLL doesn't stop the wrapping, and removing it
  doesn't start it.
- EM_SETTARGETDEVICE without a device wraps the lines at the window's
  width for a width of 0, also while the control has ES_AUTOHSCROLL, and
  not at all for any other width. With a device the lines wrap at that
  many twips. A width of 0 or less is then the window's in 2.0, and leaves
  no room in 1.0, where the 104 characters take 82 lines.
- WS_HSCROLL alone doesn't stop the wrapping in 1.0. 2.0 takes it as
  ES_AUTOHSCROLL.

## Where rust-dos differs

- GetClientSite, GetClipboardData of some text, and InsertObject and
  ImportDataObject with an object give E_NOTIMPL. Windows gives a site and
  an IDataObject with the text, and puts that object's text in (#5265).
- The callback's methods for the clipboard, dropped data and the context
  menu aren't called (#5265). In 1.0, text on the clipboard also holds
  the callback, and a control whose text is there releases it even while
  the program holds the interface.
- A null pointer makes InsertObject and ImportDataObject fault in 1.0. In
  2.0 ImportDataObject pastes the clipboard then. rust-dos gives
  E_INVALIDARG and E_NOTIMPL.
- ActivateAs gives REGDB_E_CLASSNOTREG for every class.
- Rich Edit 2.0's interface has no ITextDocument, and gives itself for
  IUnknown, where Windows gives another pointer (#5265).
- ECO_SELECTIONBAR and Rich Edit 2.0's bits 40000h and 80000h are kept
  and given back, and aren't in the window's style. ECO_READONLY doesn't
  put the scroll bars' styles back that a short text has hidden.

The probe doesn't show what Rich Edit 2.0's interface does after the
control is gone. rust-dos's stays valid while the program holds it.

## Running it

It was built with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -mwindows -o richole.exe richole.c -lole32
```

and run with `tools/guest_probe.py --kind windows`, with
`--put 'richole.exe=C:\PRB.EXE'`, `--run 'C:\PRB.EXE'`,
`--log 'C:\RICHOLE.TXT'` and `--done done`.
