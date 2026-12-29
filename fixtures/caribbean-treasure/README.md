# Caribbean Treasure (1996) boss key

`game` is the C drive for the original Win16 release. Supply the ten
files listed in `files.json`, including the two bundled Klik & Play
runtime DLLs. The replay uses an overlay and starts from DOS with
built-in Windows 98 SE, S3, a Pentium, 32 MB, 640×480 in 16-bit color,
30000 cycles, and a fixed startup time.

```sh
python -B fixtures/run.py fixtures/caribbean-treasure/boss-key.plan.json \
  --setup win98 --exe PATH_TO_RUST_DOS --arg game=PATH_TO_GAME \
  --no-state-cache
```

The first F5 hides the title and leaves the desktop visible. The
second F5 restores the same title frame, and Alt+F4 followed by Enter
returns to DOS. Main at `0a485e4e` leaves the desktop unchanged on the
second F5 while the game stays alive. Microsoft Windows 98 SE under
86Box 6.0 restores the title on the second F5. The separate
[Win16 keyboard hook probe](../probe-win16-keyboard-hook/README.md)
checks the DLL callback that allows the game to restore itself.
