# RPCRT4's UuidEqual on Windows 98 SE

This probe is for #4927: Impossible Creatures calls UuidEqual as it
starts, and the built-in Windows had no such function. It asks the real
Windows 98 SE what the function returns, and what it leaves at its
status pointer.

`uuidprb.c` writes `C:\UUID\UUID.TXT` and ends it with `done`. It sets
the status to 5A5A5A5Ah and the last error to 1234h before each call,
and logs the result, both values after the call, and how many bytes of
its arguments the function left on the stack. The calls:

- the same UUID by one pointer, and two equal UUIDs at two addresses;
- two UUIDs that differ in the lowest or the highest bit of one byte,
  for each of the 16 bytes;
- the nil UUID and a NULL pointer, with each other and with another
  UUID, in both orders;
- in child processes, since they can end one: equal UUIDs with a NULL
  status pointer, and an address without memory (FFFF0000h) as the
  first UUID, the second, both, and the status pointer. The child's
  exit code gives the result, or the exception's code.

`build.cmd` builds `UUIDPRB.EXE` with Visual Studio 2019's x86 compiler
(14.29), without the C runtime, and `subsys.py` sets its subsystem
version to 4.0.

## The run

Windows 98 SE (4.10.2222 A) on the standard machine of
[guest-probes.md](../../docs/guest-probes.md) in 86Box 6.0 (build 9001),
with nothing changed by `--set`: `results-win98se-86box.txt`. A run
needs no input. The command:

```
rust-dos-lock shared --name guest-probe-uuid -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put UUIDPRB.EXE='C:\UUID\UUIDPRB.EXE' --run 'C:\UUID\UUIDPRB.EXE' \
    --log 'C:\UUID\UUID.TXT' --done done \
    --out fixtures/probe-uuid-equal/results-win98se-86box.txt
```

`results-rust-dos.txt` is the same probe on the built-in Windows 98 SE
with #4927 fixed.

## Results

- The function is ordinal 391. It returns 1 when all 16 bytes are the
  same and 0 when any bit differs, never another value.
- A NULL pointer is the nil UUID: it equals another NULL and a UUID of
  zeros, and no other.
- The status is 0 (RPC_S_OK) after every call that returned, whatever
  the result. The last error doesn't change.
- An address without memory, for a UUID or the status, raises an access
  violation (C0000005h) in the caller. So does a NULL status pointer.
