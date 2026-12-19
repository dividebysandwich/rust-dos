# DirectPlay 8 Initialize behaviour on Windows 98 SE

This probe was for #4662 and #4663. MechCommander 2 calls
`IDirectPlay8LobbiedApplication::Initialize` with a non-null
`pdphConnection` pointing to a stack variable holding a non-zero
value; the built-in `DPNET.DLL` previously left it alone.

`dpnetinit.c` loads `OLE32.DLL`, calls `CoInitialize(NULL)`, creates
fresh and already-initialized instances of:

- `IDirectPlay8LobbiedApplication` (`lobbied` and `lobbied2`);
- `IDirectPlay8Peer` (`peer`);
- `IDirectPlay8Client` (`client`);
- `IDirectPlay8Server` (`server`);

and calls `Initialize` inside an `fs:[0]` SEH wrapper across:

- `pfn` valid, `NULL`, and `0x1000`;
- `pdphConnection` (for lobbied) writable (`rw`, initialized to
  `0x5A5A5A5A`), `NULL`, unmapped low address `0x1000`, and a mapped
  `PAGE_READONLY` page (`ro`);
- `dwFlags` equal to `0`, `1` (`DISABLEPARAMVAL`), and `2` (invalid).

It writes `C:\DPNETI\DPNETI.TXT` and quits. `build.cmd` builds
`dpnetinit.exe` with Visual Studio 2019's x86 compiler (14.29) and no C
runtime, setting subsystem version 4.0 with
`../probe-kernel32-win98/subsys.py`.

## The runs

`tools/guest_probe.py --kind windows` ran it on Windows 98 SE
(GetVersion `C0000A04`) with DirectX 8.0a installed (`w98se-dx8a.img`)
in 86Box on the script's standard machine:

```
rust-dos-lock shared --name guest-probe-dpnet -- \
    python tools/guest_probe.py --kind windows --image w98se-dx8a.img \
    --put fixtures/probe-dpnet-initialize/dpnetinit.exe='C:\DPNETI\DPNETI.EXE' \
    --run 'C:\DPNETI\DPNETI.EXE' --log 'C:\DPNETI\DPNETI.TXT' \
    --out fixtures/probe-dpnet-initialize/results-win98se-dx8a-86box.txt
```

`dpnetinit.c` omits a trailing `done` marker, so the command above uses
`guest_probe.py`'s `--settle` wait rather than `--done`. The committed
`results-win98se-dx8a-86box.txt` holds the complete 66-line log printed
by that 86Box run (with CRLF converted to LF; the initial invocation
passed `--done done`, so `guest_probe.py` printed the full log and
exited with `incomplete`).

`results-rust-dos.txt` is the same probe run on the post-review build
of #4663 with `--no-86box` and `--rust-dos`.

## Results

- `DISABLEPARAMVAL` (`dwFlags = 1`) does not skip parameter validation
  on any of the four interfaces in DirectX 8.0a, and on a fresh lobbied
  object it still clears `*pdphConnection` to `0`.
- A null message handler (`pfn = NULL`) returns:
  - `0x80004003` (`E_POINTER` / `DPNERR_INVALIDPOINTER`) on
    `IDirectPlay8LobbiedApplication::Initialize`;
  - `0x80070057` (`E_INVALIDARG` / `DPNERR_INVALIDPARAM`) on
    `IDirectPlay8Peer`, `IDirectPlay8Client` and
    `IDirectPlay8Server::Initialize`.
- A non-null unprobed handler (`pfn = 0x1000`) succeeds on all four
  interfaces.
- On `IDirectPlay8LobbiedApplication::Initialize`, a mapped
  `PAGE_READONLY` `pdphConnection` returns `0x80004003` before invalid
  flags (`0x80158340`) and before `DPNERR_ALREADYINITIALIZED`
  (`0x80158080`).
- Validation order on all four interfaces is: null handler, writable
  non-null `pdphConnection` (lobbied only), invalid flags
  (`0x80158340`), already initialized (`0x80158080`).
- On every failing call with a writable `pdphConnection`, the sentinel
  `0x5A5A5A5A` is left untouched.
- Known difference on unmapped `pdphConnection = 0x1000`: on Windows
  98 SE DirectX 8.0a, `0x1000` is not caught by `DPNET.DLL`'s pointer
  check, so `flags = 2` returns `0x80158340`, an already-initialized
  object returns `0x80158080`, and a fresh object with `flags = 0` or
  `1` faults with `0xC0000005` when writing `*pdphConnection = 0`. On
  `rust-dos`, `probe_writable` rejects both `PAGE_READONLY` and
  unmapped addresses with `0x80004003` (`DPNERR_INVALIDPOINTER`) so a
  guest write fault is not raised or leaked across the thunk.
