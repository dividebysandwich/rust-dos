# OLESVR.DLL, the 16-bit OLE 1 server library

`olesvr.c` calls the 16-bit OLESVR.DLL as an OLE 1 server does and
writes `C:\PRB\OLESVR.TXT`:

- the ordinals of its functions and `OleQueryServerVersion`;
- which registry entries of a class `OleRegisterServer` needs, over
  classes made with one entry each;
- the results of the server's and document's functions, with a valid
  handle and with 0, and whether each writes the handle or flag it is
  given a pointer to;
- the methods of the server's and documents' tables that the library
  calls, in their order. Each prints its name.

As `OLESVRR.EXE`, a copy, it tries one thing alone: a document whose
Release revokes the server.

`class32.c` asks OLESVR32.DLL which registry entries a class needs, and
writes `C:\PRB\CLASS32.TXT`. It is built with
`i686-w64-mingw32-gcc-win32 -O1 -mwindows -Wall -o class32.exe class32.c`,
and `results-class32-win98se-86box.txt` is its output.

Build olesvr.c with Open Watcom: `WATCOM=<its folder> sh build.sh`. Run it
on a Windows 98 SE image and on rust-dos (`docs/guest-probes.md`):

```
rust-dos-lock shared --name probe-win16-olesvr -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-win16-olesvr/OLESVR16.EXE='C:\PRB\OLESVR16.EXE' \
    --run 'C:\PRB\OLESVR16.EXE' --log 'C:\PRB\OLESVR.TXT' --done done \
    --out fixtures/probe-win16-olesvr/results-win98se-86box.txt
```

## What Windows 98 SE does

- A class needs a value of `protocol\StdFileEditing\server` that isn't
  empty. Without it, `OleRegisterServer` gives OLE_ERROR_CLASS (20) and
  leaves the handle as it was, in the 16-bit library and in OLESVR32.
- The second `OleBlockServer` of a server gives OLE_ERROR_SERVER_BLOCKED
  (47). `OleUnblockServer` writes 0, since no request waits.
- Every function gives OLE_ERROR_HANDLE (18) for the handle 0.
- A revoked document's handle gives 18 too. The handle of a revoked
  server isn't in the log: the 32-bit library faults on one
  (`tests/win32/data/win98-olesvr`), and rust-dos gives 18.
- `OleRevokeServerDoc` calls the document's Release, then the server's.
  `OleRevokeServer` calls the documents' Release in the order they were
  registered, then the server's. A Release that fails changes neither
  result.
- As OLESVRR.EXE, a document's Release calls `OleRevokeServer`: that
  calls the Release of both documents and of the server and gives 0, and
  then `OleRevokeServerDoc` never returns. The log ends there
  (`results-nested-win98se-86box.txt`).

## rust-dos

`results-rust-dos.txt` differs in two places. The version is the DOS
version `GetVersion` gives, which is rust-dos's own setting. Ordinals 21
to 32 aren't there: olesvr.c doesn't look for their names, and no program
seen imports them. OLESVRR.EXE goes on (`results-nested-rust-dos.txt`):
the nested call doesn't release the first document again, and
`OleRevokeServerDoc` then calls the server's Release a second time and
gives 0. CLASS32.EXE writes the same file as on Windows 98 SE.
