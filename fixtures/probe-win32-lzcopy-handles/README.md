# LZCopy from a compressed file's own handle on Windows 98 SE

When LZCopy or CopyLZFile gets a file handle that isn't an LZ handle,
for a compressed file, it has to expand the file without the caller's
LZOpenFile or LZInit. This probe asks Windows 98 SE whether that takes
an LZ handle, whether the caller's handle is still open afterwards,
and whether failed copies use up LZ handles. The review of #3525 asked
it: rust-dos closed the caller's handle after a copy that worked, and
kept an LZ handle after one that failed.

`lzhandle.c` writes a 40000-byte file of its own as literal bytes in
an SZDD wrapper (45014 bytes on the disk), then logs to
`C:\LZHANDLE\RESULTS.TXT`:

- `start`: how many LZ handles LZOpenFile gives before it fails, and
  its value then. They are closed again.
- For LZCopy and CopyLZFile in LZ32, a copy from a handle of `_lopen`
  to `dest=0`, a new file; `dest=1`, a file whose first byte another
  handle has locked; `dest=2`, the current-process pseudo-handle. Each
  line has the return, where the raw handle's pointer is (`_llseek`,
  -1 if the handle is closed) and what `_lclose` of it returns (0 when
  it was still open).
- Then 20 copies to `dest=1`, and 20 to `dest=2`, each followed by the
  count of LZ handles still free.
- `full`: with every LZ handle that LZOpenFile gives taken, what
  LZInit gives for a raw handle whose pointer is at 3 (its error, 1
  for the raw handle itself, 0 for an LZ handle), where it leaves that
  pointer, and what LZCopy gives for another raw handle, with its
  pointer afterwards.
- `end`: the free LZ handles once more, and `done`.

`build.cmd` builds `LZHANDLE.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

`results-win98se-86box.txt`: Windows 98 SE (`C0000A04`) in 86Box 6.0
on the standard machine of [guest-probes.md](../../docs/guest-probes.md),
from a copy of an installed image whose hardware setup had finished:

```
rust-dos-lock shared --name guest-probe-lzhandle -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-win32-lzcopy-handles/lzhandle.exe='C:\LZHANDLE\LZHANDLE.EXE' \
    --run 'C:\LZHANDLE\LZHANDLE.EXE' --log 'C:\LZHANDLE\RESULTS.TXT' \
    --done done
```

Nothing in the log changes between runs.

## Results

- LZCopy and CopyLZFile take no LZ handle for a raw handle: with all
  15 taken, the copy still returns 40000, and 20 failed copies of each
  kind leave all 15 free.
- The caller's handle stays open after the copy, whether it worked
  (40000) or failed (-2 for the locked destination, -1 for the
  pseudo-handle). After a copy that read the file, its pointer is at
  the file's end (45014). The pseudo-handle fails before anything is
  read, and the pointer stays at 0.
- LZOpenFile gives 15 LZ handles, then -1. LZInit still gives an LZ
  handle then, and leaves the raw handle's pointer just past the
  14-byte header. rust-dos's LZOpenFile gives 16 LZ handles and then
  the file's own handle, and its LZInit reads the whole file: #3548
  has these.

The built-in Windows 98 SE at `a32f2ac94` gives the same lines for
every LZCopy and CopyLZFile call.
