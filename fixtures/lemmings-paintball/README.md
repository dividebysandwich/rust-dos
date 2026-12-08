# Lemmings Paintball (Windows CD)

## Stock installer

This scene uses the unpatched disc containing Lemmings Paintball and
Lemmings for Windows 95. The edition number is not known. Use the CUE
and its companion BIN, identified by XXH3-128 in `files.json`.

```sh
python fixtures/run.py fixtures/lemmings-paintball/setup.plan.json \
    --setup s3 --exe RUST-DOS --work WORK --name NAME \
    --arg empty=EMPTY_C --arg disc=PAINTBALL.CUE
```

`EMPTY_C` is an empty directory supplied by the runner as C: with a
private overlay. The original CD is read-only on D:. The scene runs
`D:\LEMBALL\SETUP.EXE` directly from DOS. It uses built-in Windows 98 SE,
an S3 Trio, a Pentium II and 64 MB of memory, at 100000 cycles and a
fixed start time. It stops at 16 seconds and presses nothing. It checks
installer startup, not the rest of the wizard.

Read the three counts in the emulator log. On main at `df0c9c814`, the
first LZCopy returns 28,672 and the second returns -4. The screenshot
shows the setup initialization error (Error 104), not a welcome page.
At `bc9e96b6d`, the same calls return 28,672 and 628,224. A third
returns 23,216, and the original InstallShield welcome page is shown.

| Build | Emulated time (ns) | Instructions | Picture (XXH3-128) |
| --- | ---: | ---: | --- |
| `df0c9c814` | 16000000010 | 49107 | `55de1c19388ea58d9ae0eeb3b14b310d` |
| `bc9e96b6d` | 16000000000 | 1597435438 | `56b15fdac56cbc94c8015967a2a821a5` |
