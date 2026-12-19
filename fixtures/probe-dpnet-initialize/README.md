# DirectPlay 8 Initialize behaviour on Windows 98 SE

This probe was for #4662 and #4663. MechCommander 2 calls
`IDirectPlay8LobbiedApplication::Initialize` with a non-null
`pdphConnection` pointing to a stack variable holding a non-zero
value; the built-in `DPNET.DLL` previously left it alone.

`dpnetinit.c` loads `OLE32.DLL`, calls `CoInitialize(NULL)`, logs
`IsBadWritePtr`/`IsBadCodePtr` for the probe addresses (`0x1000`,
`0x00200000`, a mapped `PAGE_READONLY` page `ro`, and a `MEM_RESERVE`
/ `PAGE_NOACCESS` page `res`), creates fresh and already-initialized
instances (both `pre_init_flags = 0` and `pre_init_flags = 1`) of:

- `IDirectPlay8LobbiedApplication` (`lobbied`, `lobbied_after`,
  `lobbied2`, and `lobbied2f1`);
- `IDirectPlay8Peer` (`peer`);
- `IDirectPlay8Client` (`client`);
- `IDirectPlay8Server` (`server`);

and calls `Initialize` inside an `fs:[0]` SEH wrapper across:

- `pfn` valid, `NULL`, `0x1000`, `res`, and `0x00200000`;
- `pdphConnection` (for lobbied) writable (`rw`, initialized to
  `0x5A5A5A5A`), `NULL`, `0x1000`, `res`, `0x00200000`, and `ro`;
- `dwFlags` equal to `0`, `1` (`DISABLEPARAMVAL`), `2` (invalid), and
  `3` (`DISABLEPARAMVAL | 2`).

`lobbied_after` calls `Initialize` with `ph = ro` and `ph = res`,
then calls a valid `Initialize` on the same object to confirm the
object stayed uninitialized. It writes `C:\DPNETI\DPNETI.TXT`, prints
`done`, and quits. `build.cmd` builds `dpnetinit.exe` with Visual
Studio 2019's x86 compiler (14.29) and no C runtime, setting subsystem
version 4.0 with `../probe-kernel32-win98/subsys.py`.

## The runs

`tools/guest_probe.py --kind windows` ran it on Windows 98 SE
(GetVersion `C0000A04`) with DirectX 8.0a installed (`w98se-dx8a.img`)
in 86Box on the script's standard machine, and on `rust-dos`
(`issue-4662-r2-quick`):

```
rust-dos-lock shared --name guest-probe-dpnet-v2 -- \
    python tools/guest_probe.py --kind windows --image w98se-dx8a.img \
    --put fixtures/probe-dpnet-initialize/dpnetinit.exe='C:\DPNETI\DPNETI.EXE' \
    --run 'C:\DPNETI\DPNETI.EXE' --log 'C:\DPNETI\DPNETI.TXT' --done done \
    --out fixtures/probe-dpnet-initialize/results-win98se-dx8a-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-dpnet-initialize/results-rust-dos.txt
```

Both `results-win98se-dx8a-86box.txt` and `results-rust-dos.txt` were
written directly with `--done done` (exit 0, CRLF converted to LF).

## Results

- `ptr` confirms Windows 98 SE's first-MB quirk
  (`tests/win32/data/win98-first-megabyte.txt`): `0x1000` reports
  `badW=0 badC=0`, while `0x00200000` and `res` (`MEM_RESERVE`) report
  `badW=1 badC=1` and `ro` (`PAGE_READONLY`) reports `badW=1 badC=0`.
- `DISABLEPARAMVAL` (`dwFlags = 1`) does not skip parameter validation
  on any of the four interfaces in DirectX 8.0a, either on the call
  itself or on subsequent calls after initializing with `flags = 1`
  (`lobbied2f1`, `init2f1`). On a fresh lobbied object it still clears
  `*pdphConnection` to `0`. `dwFlags = 3` (`DISABLEPARAMVAL | 2`)
  returns `0x80158340` (`DPNERR_INVALIDFLAGS`) on all four interfaces.
- A null message handler (`pfn = NULL`) returns:
  - `0x80004003` (`E_POINTER` / `DPNERR_INVALIDPOINTER`) on
    `IDirectPlay8LobbiedApplication::Initialize`;
  - `0x80070057` (`E_INVALIDARG` / `DPNERR_INVALIDPARAM`) on
    `IDirectPlay8Peer`, `IDirectPlay8Client` and
    `IDirectPlay8Server::Initialize`.
- A non-null invalid handler (`pfn = res` and `pfn = 0x00200000`,
  where `IsBadCodePtr` returns `1`) succeeds on all four interfaces,
  confirming `pfn` is not probed.
- On `IDirectPlay8LobbiedApplication::Initialize`, `pdphConnection`
  pointing to `PAGE_READONLY` (`ro`), `MEM_RESERVE` (`res`), or
  unmapped `0x00200000` returns `0x80004003` before invalid flags
  (`0x80158340`) and before `DPNERR_ALREADYINITIALIZED`
  (`0x80158080`), and leaves the object uninitialized
  (`lobbied_after` succeeds with `HR=0x00000000 h=0x00000000`).
- Validation order observed across the four interfaces (for a valid
  object) is: null handler, writable non-null `pdphConnection`
  (lobbied only), invalid flags (`0x80158340`), already initialized
  (`0x80158080`).
- On every failing call with a writable `pdphConnection`, the sentinel
  `0x5A5A5A5A` is left untouched.
- The only 5 differences between `results-win98se-dx8a-86box.txt` and
  `results-rust-dos.txt` are caused by Windows 98 SE's first-MB quirk
  at `0x1000`: Win98 SE reports `badW=0 badC=0` for `0x1000` (so
  `ph = 0x1000` bypasses `DPNET.DLL`'s `IsBadWritePtr` check, returns
  `0x80158340` for `flags = 2` and `0x80158080` when already
  initialized, and faults with `0xC0000005` on write when fresh),
  whereas `rust-dos` reports `badW=1 badC=1` and returns `0x80004003`
  (`DPNERR_INVALIDPOINTER`) cleanly.
