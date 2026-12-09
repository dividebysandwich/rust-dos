# Great Adventures: Pirate Ship (1997)

The CD release, version unknown, installed on built-in Windows 98 SE.
The installed drive has `Program Files` and `WINDOWS` at its root.
The disc is mounted in D:, and the installation is mounted in C: with
a writable overlay.

The `s3` setup starts `START32.EXE` from power-on. It uses an S3 Trio,
Pentium II, 64 MB and a 16-bit desktop. The 32-bit projector joins
`XOBGLU16.DLL` through flat thunks, then calls `KERNEL32.MapSLFix` to
translate 16-bit pointers. The log shows those calls. At 45 emulated
seconds the crew sign-in book is visible.

```sh
python fixtures/run.py fixtures/great-adventures-pirate-ship/intro.plan.json \
  --setup s3 --exe EXE --work WORK --name NAME --arg game=INSTALL --arg disc=ISO
```

On `d8778aae4`, the 15, 30 and 45 second frame hashes are
`424d4c13dd35d93026566d2d6d51d2bc`, `94468c748eaa0ca29ceae45dc6f24e0c`
and `0f4241ee5c11f7bf0e0b358ee73559fa`, respectively.
