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

Read the three counts in the emulator log. The control build
`15f8786dd` has the same runtime source as main at `2580568e1`. Its
first LZCopy returns 28,672 and the second returns -4. The picture
shows setup initialization Error 104. At `8cab7c0a6`, the calls
return 28,672 and 628,224. A third returns 23,216, and InstallShield
shows the welcome page.

| Build | Emulated time (ns) | Instructions | Picture (XXH3-128) |
| --- | ---: | ---: | --- |
| `15f8786dd` | 16000000010 | 49107 | `55de1c19388ea58d9ae0eeb3b14b310d` |
| `8cab7c0a6` | 16000000000 | 1597435438 | `56b15fdac56cbc94c8015967a2a821a5` |
