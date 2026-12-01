# OLE 1's DDE conversation on Windows 98 SE

This probe is for #2643. It is where `win32_ole1_tests.rs` takes what
Windows 98 SE's OLECLI32.DLL and OLESVR32.DLL send each other, and the
order in which they call the client's and the server's callbacks. The
tests don't read these files.

`olewire.c` is the OLE 1 probe of `../win98-olesvr` cut down to its part
E, the client linking to the probe's own server through the two
libraries, with `wire.h`'s hooks in both processes. The hooks log every
DDE message a thread takes or is sent before its window procedure runs:
its windows with their classes and processes, its atoms by name, its
formats, and the first 256 bytes of its blocks. The other files it
builds with are those of `../win98-olesvr` and `../win98-dde`, unchanged
(`build.sh`).

It ran once, from `D:\` of Windows 98 SE booted in rust-dos, and each
process added its lines to `D:\OLEPRB.TXT`, with the case's number and
its process and thread IDs. A callback that a library calls logs a line
with `>` when it starts and one with `<` when it returns; the probe's own
calls of the libraries log `->` and `<-`.

The cases, each in a process of its own (`OLEWIRE C n`):

- E0 makes an embedded object with OleCreate, activates it, and has the
  server save and close it;
- E1 saves an object to a stream, releases it, loads it back and
  activates it, which starts the server again;
- E2 links to a file, updates and activates the link;
- E3 activates an object while its server is blocked;
- E4 activates an object whose DoVerb answers that the server is busy;
- E5 and E6 make an embedded object from the clipboard, with blocks
  without and with GMEM_DDESHARE, and E7 a link from the clipboard;
- E8 and E9 register a handler DLL under `handler` and `handler32`.
  The DLL wasn't on the machine, so these cases don't show what
  OLECLI32 calls in a handler. In E9 the server stopped inside its
  OLE_CLOSED notification and never logged its end;
- E10 has the server call OleRevokeObject.

## The results

`results-win98se.txt` is the log, with one thing taken out: a
broadcast WM_DDE_INITIATE reaches every top-level window, the shell's
included, and only those reaching the windows of the two libraries
(`OleSrvrWndClass`, `OleDocWndClass`, `SrvrWndClass` and `DocWndClass`)
and the probe's own (`OlePrbServer`) are kept. Bytes of a block after
what its sender wrote are what the heap held before.
