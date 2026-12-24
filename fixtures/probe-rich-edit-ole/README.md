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
  objects, ActivateAs gives REGDB_E_CLASSNOTREG, and SetHostNames,
  InPlaceDeactivate and ContextSensitiveHelp succeed.
- EM_SETOLECALLBACK releases the callback before and then takes a
  reference to the new one. Rich Edit 1.0 releases it when the control is
  destroyed. 2.0 doesn't, at least while the program holds the interface,
  as the probe does: its first control leaves the callback a reference,
  so the second one's AddRef gives 3. 2.0 answers 0 to a null pointer and
  keeps the one it has.
- Rich Edit 1.0's interface stays valid after the control is gone until
  the program releases it. The probe doesn't call 2.0's then.
- Null pointers make InsertObject and ImportDataObject fault in 1.0. In
  2.0 InsertObject gives E_INVALIDARG and ImportDataObject succeeds.
- EM_SETOPTIONS answers the options after it, and they are the control's
  styles where a style has the bit. An operation that doesn't exist
  changes nothing.
- EM_SETTARGETDEVICE with a width of 0 wraps the lines at the window's
  width, also in a control made with ES_AUTOHSCROLL. A width without a
  device stops the wrapping, and with a device the lines wrap at that many
  twips. Taking ES_AUTOHSCROLL away with EM_SETOPTIONS doesn't make the
  lines wrap. In these lines of the log, the number of lines is the one
  before the message, as the compiler makes the calls from the last
  argument on.

## Where rust-dos differs

- GetClientSite, GetClipboardData of some text, and InsertObject and
  ImportDataObject with an object give E_NOTIMPL. Windows gives a site and
  an IDataObject with the text. The probe has no object to put in.
- Where Rich Edit 1.0 faults on a null pointer, it answers as 2.0 does.
- Rich Edit 2.0's interface has no ITextDocument.
- The callback's methods for the clipboard, dropped data and the context
  menu aren't called.
- ECO_SELECTIONBAR and Rich Edit 2.0's bits 40000h and 80000h are kept
  and given back, and aren't in the window's style.

The probe doesn't show these, and rust-dos does what fits the rest:

- EM_SETTARGETDEVICE with a width of 0 also wraps the lines while the
  control has ES_AUTOHSCROLL. The probe had taken it away by then.
- Rich Edit 2.0's interface stays valid after the control is gone while
  the program holds it, as 1.0's does. The callback is released with the
  control if the program doesn't hold the interface then, and otherwise
  not at all.

## Running it

It was built with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -mwindows -o richole.exe richole.c -lole32
```

and run with `tools/guest_probe.py --kind windows`, with
`--put 'richole.exe=C:\PRB.EXE'`, `--run 'C:\PRB.EXE'`,
`--log 'C:\RICHOLE.TXT'` and `--done done`.
