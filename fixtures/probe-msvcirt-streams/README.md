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
  buffer's put area holds.

`build.cmd` builds `IRTPRB.EXE` with Visual Studio 2019's x86 compiler,
without the C runtime, importing only from KERNEL32 and VERSION, and
sets its subsystem version to 4.0 with `probe-dpnh-win98/subsys.py`.

## The run

Windows 98 SE (4.10.2222 A), as it installs, on the standard machine of
[guest-probes.md](../../docs/guest-probes.md) in 86Box 6.0 (build 9001),
nothing changed by `--set`: `results-win98se-86box.txt`.

```
rust-dos-lock shared --name guest-probe-irt -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-msvcirt-streams/irtprb.exe='C:\IRTPRB\IRTPRB.EXE' \
    --run 'C:\IRTPRB\IRTPRB.EXE' --log 'C:\IRTPRB\IRTPRB.TXT' --done done \
    --out fixtures/probe-msvcirt-streams/results-win98se-86box.txt \
    --timeout 1500
```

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
