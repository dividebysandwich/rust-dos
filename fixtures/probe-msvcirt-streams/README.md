# MSVCIRT.DLL's standard streams on Windows 98 SE

This probe is for #4839. DirectX 9's PSISDECD.DLL (the copy Devastation's
setup installs) imports three things from MSVCIRT.DLL, the iostream
library of Visual C++ 4.2 and later: `cerr`, `endl` and
`ostream::operator<<(const char *)`. Windows 98 SE has MSVCIRT.DLL
4.20.0.6164 in its system directory. The probe shows how that DLL lays
out its standard streams `cin`, `cout`, `cerr` and `clog` when it loads,
and what writing a string and `endl` to them does.

`irtprb.c` is a console program. It writes `C:\IRTPRB\IRTPRB.TXT` and
ends it with `done`. It logs:

- Windows' version, LoadLibraryA of `msvcirt.dll`, the file's path and
  version, and the number of its exports;
- for each of the four streams, the first 60h bytes of the object, the
  table its first dword points at (the vbptr's table of virtual base
  offsets), and the first 58h bytes of the buffer that its `ios` points
  at. Each dword is shown as the export it points at, as the stream it
  points into, as a place in MSVCIRT's image, as a number (below 10000h
  or above FFFF0000h), or as an address elsewhere and whether it can be
  read, since heap addresses change from run to run;
- `operator<<(const char *)`, `endl` and `flush` called on `cout`, `cerr`
  and `clog`, each with whether it returns the stream, and after each
  the `ios`'s state, flags, whether it is tied, and how many bytes the
  buffer's put area holds;
- reads through `cin`, with keys typed into the console by a second
  thread with WriteConsoleInputA: `cin.read(buffer, 4)` with "abc" and
  Enter typed after 1.5 s; `cin.read(buffer, 7)` with "de" and Enter
  after 1.5 s and "fgh" and Enter after 3 s; `cout << cin.rdbuf()` with
  "xy" and Enter after 1.5 s and Ctrl+Z and Enter after 3 s. Each logs
  whether the call took at least a second, `cin`'s state and the two
  dwords after its vbptr, and the bytes read. A third thread ends the
  program after 20 s if a read never returns;
- the `exception` class made through MSVCIRT.DLL's exports and then
  MSVCRT.DLL's: `exception("probe message")` and `exception()`, the
  four dwords of each (as its DLL's vtable, the other DLL's, the
  message's address, another address or a number), `what()`, and a
  copy made by the copy constructor.

`IRTGUI.EXE`, from the same source with `GUI` defined, is a Windows
program, so it has no console and no standard error handle. Before it
loads MSVCIRT.DLL it makes `C:\IRTPRB\OUT.TXT` its standard output with
SetStdHandle. It writes `C:\IRTPRB\IRTGUI.TXT` with the same lines as
the console program up to the writes, then the standard error handle
and the bytes of `OUT.TXT`.

`build.cmd` builds both with Visual Studio 2019's x86 compiler, without
the C runtime, importing only from KERNEL32 and VERSION, and sets their
subsystem version to 4.0 with `probe-dpnh-win98/subsys.py`.

## The runs

Windows 98 SE (4.10.2222 A), as it installs, on the standard machine of
[guest-probes.md](../../docs/guest-probes.md) in 86Box 6.0 (build 9001),
nothing changed by `--set`: `results-win98se-86box.txt` for
`IRTPRB.EXE` and `results-gui-win98se-86box.txt` for `IRTGUI.EXE`, run
the same way with its own names.

```
rust-dos-lock shared --name guest-probe-irt -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-msvcirt-streams/irtprb.exe='C:\IRTPRB\IRTPRB.EXE' \
    --run 'C:\IRTPRB\IRTPRB.EXE' --log 'C:\IRTPRB\IRTPRB.TXT' --done done \
    --out fixtures/probe-msvcirt-streams/results-win98se-86box.txt \
    --timeout 1500
```

The Windows program on rust-dos's built-in Windows 98 SE with this
change, `results-gui-rust-dos.txt`: `cout`'s file holds the same bytes,
and `cerr` the same state. `clog` gets state 6 at the `<<`, where
Windows has 0 and then 2 at `endl`, and the put areas stay empty,
since the built-in filebuf writes each byte at once (#4858). The
console program can't run there yet: its first read of the console
ends the program with a page fault, as any console read through
MSVCRT.DLL does (#4857).

## What it shows

Offsets in an `ios` are from the `ios`'s start.

- `cout`, `cerr` and `clog` are `ostream_withassign` objects: the vbptr
  (the export `??_8ostream_withassign@@7B@`, whose table is 0 and 8),
  a zero dword, and the `ios` at 8. `cin` is an `istream_withassign`:
  the vbptr (`??_8istream_withassign@@7B@`, table 0 and 0Ch), two zero
  dwords, and the `ios` at 0Ch. These are the layouts of Visual C++ 2's
  classes that msvcrt/iostream.rs already builds.
- Each `ios` has the vtable export `??_7ostream_withassign@@6B@` or
  `??_7istream_withassign@@6B@` at 0, its buffer at 4, state 0 at 8,
  `x_delbuf` 1 at 1Ch, precision 6 at 28h, a space (20h) to fill at 2Ch
  and width 0 at 30h. At 34h it has FFFFFFFF and then a critical
  section (the lock).
- `x_tie` (20h): 0 for `cout`, `cout` for `cin`, `cerr` and `clog`.
  Flags (24h): 1 (`skipws`) for `cin`, 2000h (`unitbuf`) for `cerr`, 0
  for `cout` and `clog`.
- Each stream has a filebuf of its own on the heap: the vtable export
  `??_7filebuf@@6B@` at 0, 0 at 4 and 8, FFFFFFFF (EOF, the last
  character) at 0Ch, no get or put area, FFFFFFFF and a critical
  section at 30h, the descriptor at 4Ch (0 for `cin`, 1 for `cout`, 2
  for `cerr` and `clog`) and 0 at 50h and 54h.
- `operator<<`, `endl` and `flush` return the stream and leave its
  state 0. `cout` and `clog` keep the 10 bytes written in their put
  area until `endl`, which empties it. `cerr`, with `unitbuf`, has
  nothing in its put area after each call.
- In the Windows program, `cout`'s text reaches the file at `endl` as
  "probe text" and CR LF. The standard error handle is FFFFFFFF, and
  writes to `cerr` and `clog` fail where they flush: `cerr << text`
  leaves state 6 (`failbit` and `badbit`) and its 10 bytes in the put
  area, and `endl` and `flush` change neither; `clog << text` leaves
  state 0, and `endl` state 2 (`failbit`) with 11 bytes in the put area.
- `cin.read` waits for the console's line, and goes on reading lines
  until it has its count: the second read gives "de\nfgh\n" after both
  lines, state 0, and 7 in the dword at 8 (the count read). `cout <<
  cin.rdbuf()` waits too and copies up to Ctrl+Z, leaving "xy\n" in
  `cout`'s put area.
- MSVCIRT.DLL's `exception` is laid out and behaves as MSVCRT.DLL's: the
  vtable at 0, at 4 a copy of the message (0 for `exception()`), at 8 1
  if the object owns that copy, and `what()` gives the copy, or
  "Unknown exception" without one; a copy owns a copy of its own, or
  shares the 0. Each DLL's object has that DLL's own vtable.
