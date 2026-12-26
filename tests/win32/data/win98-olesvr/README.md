# What Windows 98 SE's OLESVR32.DLL does with no client

This probe is for #2430. It is where `win32_olesvr_tests.rs` takes the
values that Windows 98 SE gives: the exports of OLE 1's two libraries,
and what OLESVR32's functions do for a server that no client has
reached. The tests don't read these files.

It is the program whose parts A and B are in `../win98-dde`, run once,
with parts C, D and E after those. Each process adds its lines to
`D:\OLEPRB.TXT`, a path in the emulated machine, with the case's number
and its process and thread IDs. A callback that the library calls logs
a line with `>` when it starts and one with `<` when it returns.

- **Part C** loads OLESVR32.DLL and OLECLI32.DLL, looks each export up
  by name and each ordinal from 1 to 200, and calls
  `OleQueryServerVersion` and `OleQueryClientVersion`.
- **Part D** registers two classes of its own under
  `HKEY_CLASSES_ROOT` and runs each of its 29 cases in a process of its
  own (`OLEPRB D n`), so that a fault ends only that case:
  - D0 registers a class with no key, and a class twice, with `use` 0
    and 1;
  - D1 blocks and unblocks a server: unblock with no block, block and
    unblock, block twice and unblock three times;
  - D2 saves, renames, reverts and revokes a document;
  - D3 revokes a server with a document open, and D4 one with none;
  - D5 to D28 call the eight functions that take a handle with handle
    0, with 1234h, and with a revoked handle of their own kind: three
    cases for each, in the order of `with_handle` in `oletest.c`.
- **Part E** links a client to a server through the two libraries, and
  its handler DLL isn't here. Its results aren't committed with this
  probe.

## The files

`oleprb.c`, `oletest.c`, `olecall.h` and `oleprb.h` are the files that
were run, unchanged. `oledde.c` and `oleprb2.h` are the ones in
`../win98-dde`, which `build.sh` adds to the compiler's `INCLUDE` after
this folder. `../win98-dde/oleprb.h` is a shorter copy of this folder's
`oleprb.h`, and the compiler uses this one, since `oleprb.c` includes it
first.

The program that ran was built with Open Watcom 2.0 beta (the build of
2026-10-01), with the `wcl386` line that `build.sh` has; its SHA-256 was
79cd755a04477e777278e3e25bde29097f281638c4df6740b907f3d6ccbd363f.
`build.sh` builds these files in the current folder, with the
compiler's folder in `WATCOM`. That build gave a program of the same
size, 52736 bytes, which differs only in its PE header's time stamp, and
it wasn't run.

## Results

`results-win98se.txt` holds the log's first two lines, and lines 1192 to
1722, parts C and D, with LF line ends where the probe wrote CRLF. The
run was in Windows 98 SE booted in rust-dos, on a private copy that had
been used before, so it isn't an untouched installation. Started from
Start > Run. The codes are the ones in Open Watcom's `ole.h`.

- **Part C** (lines 3 to 153): OLESVR32 exports 12 names, at ordinals 1
  to 12, in this order: WEP, OleRegisterServer, OleRevokeServer,
  OleBlockServer, OleUnblockServer, OleRegisterServerDoc,
  OleRevokeServerDoc, OleRenameServerDoc, OleRevertServerDoc,
  OleSavedServerDoc, OleRevokeObject and OleQueryServerVersion. There is
  no other ordinal up to 200. `OleQueryServerVersion` gives 1001h.
- **Part D** is on lines 154 to 533.
- **D0:** a class with no key gives OLE_ERROR_CLASS (20) and leaves the
  handle as it was (1234h). A class registered twice gives OLE_OK both
  times, with two handles, for both values of `use`.
- **D1:** `OleUnblockServer` gives OLE_OK and writes 0 to its flag, with
  and without a block. A second `OleBlockServer` gives
  OLE_ERROR_SERVER_BLOCKED (47).
- **D2:** save, rename and revert give OLE_OK. `OleRevokeServerDoc`
  calls the document's Release and then the server's, inside the call,
  and gives OLE_OK.
- **D3 and D4:** `OleRevokeServer` calls each document's Release, then
  the server's, inside the call, and gives OLE_OK.
- **D5 to D28:** handle 0 gives OLE_ERROR_HANDLE (18) in all eight
  functions, and leaves `OleUnblockServer`'s flag and
  `OleRegisterServerDoc`'s handle as they were. Handle 1234h faults
  (C0000005) in all eight, and so does a revoked server's handle in the
  four functions that take one. A revoked document's handle gives 18.
  A case that faulted ended with exit code 77.
