# Space Empires IV Gold 1.60

The English title screen gives version 1.60 Gold. No patch was added.
Use the expanded SEIV_Gold folder on the disc. Copy that entire folder
into a new directory, preserving the long names. No installer is needed
for this copy. Keep the original CUE sheet and its BIN together.

## Menu

```sh
python fixtures/run.py fixtures/space-empires-iv-gold/menu.plan.json \
    --setup voodoo3 --exe EXE --work WORK --name NAME \
    --arg installed=DIR --arg disc=CUE --no-state-cache
```

DIR contains SEIV_Gold and is the root of C: under an overlay. CUE
is the read-only CD in D:. The XXH3-128 values in `files.json` identify
the sheet, its track, the game, its path selection and its settings.
They do not cover every picture or sound.

This starts SE4.EXE without input on built-in Windows 98 SE with a
Pentium II, 128 MB and Voodoo 3 at 800x600 in 32-bit color. The plan
uses 150000 cycles and a fixed clock. It covers offline startup only.

This scene needs the unconnected stream handles in 173fa86bb (#4808).
At 5, 15 and 30 emulated seconds the pilot on that code showed the
menu. Through the last stop the log had two successful stream opens
and two successful datagram opens. On f37295bd6 all three stops showed
ESockError. The first stream open returned INVALID_SOCKET.
