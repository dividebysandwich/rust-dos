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

## The run

Windows 98 SE (GetVersion C0000A04) with its Internet Explorer 5 ran in
86Box 6.0 on the standard machine of `tools/guest_probe.py`:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put urlprb.exe='C:\PRB\URLPRB.EXE' --run 'C:\PRB\URLPRB.EXE' \
    --log 'C:\PRB\URLPRB.TXT' --done done \
    --out results-win98se-86box.txt
```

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
  URL ("C:\WINDOWS" is "file:///C:/WINDOWS"), the empty string the
  current directory's ("file:///C:/PRB"), and NULL takes the URL away:
  GetURL then gives S_FALSE and NULL, as it does on a new object. The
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
  on a new object and after a Load, S_OK after SetURL, and S_FALSE
  after Save with remembering.
- **GetCurFile** gives S_FALSE and "*.url" before there is a file, and
  the file after a Save that remembers it or a Load.
- **Save** writes the section `[InternetShortcut]` with `URL=` when the
  URL changed since the last save, and `Modified=` always: the
  FILETIME's eight bytes in hex and their sum's low byte, as
  WritePrivateProfileStruct writes a structure. Between them come what
  IShellLinkA's setters gave it, in this order: `WorkingDirectory=`,
  `Hotkey=` and `ShowCommand=` in decimal, `IconIndex=` and
  `IconFile=`; an object whose setters weren't called writes none of
  them. It keeps the file's other sections. Save(NULL) saves to the
  current file and leaves the object clean, whatever its second
  argument. It answers S_OK also when the folder isn't there.
- **Load** answers S_OK, also for a file that isn't there, and doesn't
  change the URL: it only names the current file.

## On rust-dos

`guest_probe.py --no-86box --rust-dos` ran the same program on
rust-dos's built-in Windows, on a build of 1ba00415f:
`results-rust-dos.txt`. It differs from Windows 98 SE's log in these
lines only:

- **IPersistStream** isn't there (#4066).
- **SetURL("")** gives the current folder's file URL on both. rust-dos
  started the probe from C:\, and Windows from its own folder, C:\PRB.
- **Pointers and `Modified=`** differ: the address GetCurFile gives and
  the time each file was saved.
