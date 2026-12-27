# What the InternetShortcut class does on Windows 98 SE

Final Fantasy VIII's setup (InstallShield 5) calls CoCreateInstance for
CLSID_InternetShortcut with IUniformResourceLocatorA from its
_WUTL951.DLL, as it makes the shortcuts, and releases the object at
once: it only looks for the class. rust-dos had no such class, the call
failed with REGDB_E_CLASSNOTREG, and the setup's script then skipped
the rest of that part: the .url shortcuts and the EAX installer, so
FF8.EXE stopped for want of EAX.DLL.

`urlprb.c` is a Windows program. It makes an Internet shortcut, asks it
for each interface, calls SetURL with URLs with and without a scheme
and with each flag, reads each result back with GetURL, calls
IShellLinkA's GetPath and SetPath, and IPersistFile's GetClassID,
IsDirty, GetCurFile, Save (with and without remembering the file, and
into a folder that isn't there) and Load (of a file written by hand and
of one that isn't there). A third object takes URLs with a query, a
fragment, a later "://" and a UNC path, SetPath(NULL), GetPath with a
WIN32_FIND_DATA, IShellLinkA's SetWorkingDirectory, SetHotkey,
SetShowCmd and SetIconLocation before a Save, and Save(NULL, FALSE). It
logs each HRESULT and the bytes of each file Save wrote. `build.cmd`
builds it.

`urlsave.c` asks what `Modified=` holds and when `URL=` is written. It
logs the system time before each save and saves seconds apart: a
changed object, the same object clean to another file and to a file it
remembers, after SetURL of the same URL and of another one. It saves a
changed object to a file it doesn't remember, an object that never
changed, and one whose IShellLinkA setters were given their default
values, then SetWorkingDirectory alone. It calls SetURL("") on a new
object and after an http: and a file: URL, with the current directory
logged. `build.cmd` builds it too.

## The run

Windows 98 SE (GetVersion C0000A04) with its Internet Explorer 5 ran in
86Box 6.0 on the standard machine of `tools/guest_probe.py`:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put urlprb.exe='C:\PRB\URLPRB.EXE' --run 'C:\PRB\URLPRB.EXE' \
    --log 'C:\PRB\URLPRB.TXT' --done done \
    --out results-win98se-86box.txt
```

`urlsave.exe` ran the same way, as `C:\PRB\URLSAVE.EXE` with its log
`C:\PRB\URLSAVE.TXT`: `results-urlsave-win98se-86box.txt`.

## Results

- **CoCreateInstance gives the object.** It has IUnknown,
  IUniformResourceLocatorA and W, IShellLinkA, IPersistFile, IPersist
  and IPersistStream, and no IDispatch.
- **SetURL** keeps a URL with a scheme as it is ("http://...a b",
  "mailto:a@example.com") and adds the "/" a host alone lacks
  ("http://www.example.com" becomes "http://www.example.com/"). Without
  a scheme it fails with URL_E_INVALID_SYNTAX (0x80041001) and keeps the
  URL it had, unless flag 1 (guess the scheme) is set: then "www.x"
  gets "http://" and "ftp.x" "ftp://"; "example.com" fails with flag 1
  or flag 2 alone and gets "http://" with both. A path becomes a file
  URL ("C:\WINDOWS" is "file:///C:/WINDOWS"), and NULL takes the URL
  away: GetURL then gives S_FALSE and NULL, as it does on a new object.
  The empty string gives the current directory's file URL when the URL
  is a file: one ("file:///C:/WINDOWS" with C:\WINDOWS current), fails
  with URL_E_INVALID_SYNTAX when it is an http: one, and answers S_OK
  and leaves a new object without a URL (`urlsave.c`). The
  "/" goes where the host ends, before a query or a fragment
  ("http://example.com?id=1" is "http://example.com/?id=1"), and a
  "://" after another colon, as in "mailto:...?body=see http://x", adds
  nothing. A UNC path "\\server\share\f.htm" is
  "file://server/share/f.htm".
- **IShellLinkA's GetPath** gives the URL and fills a WIN32_FIND_DATA
  with zeros. **SetPath** sets the URL, and SetPath(NULL) takes it away.
  SetWorkingDirectory, SetHotkey, SetShowCmd and SetIconLocation answer
  S_OK.
- **GetClassID** gives CLSID_InternetShortcut. **IsDirty** is S_FALSE
  on a new object and after a Load, S_OK after SetURL (also of the URL
  it has) and after SetWorkingDirectory, and S_FALSE after any Save,
  also one to a file it doesn't remember (`urlsave.c`).
- **GetCurFile** gives S_FALSE and "*.url" before there is a file, and
  the file after a Save that remembers it or a Load.
- **Save** writes the section `[InternetShortcut]` with `URL=` when the URL
  changed since the last save (not after SetURL of the URL it had), and
  `Modified=` always: the FILETIME's eight bytes in hex and their sum's low
  byte. `Modified=` is the time of the last change, SetURL or
  SetWorkingDirectory, even one that left the value as it was: a save
  seconds later writes the time of the SetURL before it, and clean saves to
  other files write the same time again. An object that never changed writes
  0 (`urlsave.c`). Between them come what IShellLinkA's setters gave it, in
  this order: `WorkingDirectory=`, `Hotkey=` and `ShowCommand=` in decimal,
  `IconIndex=` and `IconFile=`; an object whose setters weren't called, or
  were given their default values (an empty folder, hotkey 0, SW_SHOWNORMAL,
  an empty icon file), writes none of them. In a file that is there, the
  keys it has stay where they are and new ones go at the end. It keeps the
  file's other sections. Save(NULL) saves to the current file and leaves the
  object clean, whatever its second argument. It answers S_OK also when the
  folder isn't there.
- **Load** answers S_OK, also for a file that isn't there, and doesn't
  change the URL: it only names the current file.

## On rust-dos

`guest_probe.py --no-86box --rust-dos` ran both programs on rust-dos's
built-in Windows, on a build of 448ebf70b: `results-rust-dos.txt` for
`urlprb.exe` and `results-urlsave-rust-dos.txt` for `urlsave.exe`.
`urlsave.exe`'s log differs from Windows 98 SE's only in the times:
each `system time` and the `Modified=` value saved after it. The files
have the same keys in the same order and the same lengths. `urlprb.exe`'s
log differs in these lines only:

- **IPersistStream** isn't there (#4066).
- **SetURL("")** gives the current folder's file URL on both. rust-dos
  ran the probe with C:\ as its current folder, and Windows with
  C:\PRB. Neither log records the folder.
- **Pointers and `Modified=`**: the address GetCurFile gives, and the
  time of each object's last change.
