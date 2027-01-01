# Exit after a Win32 host installs a Win16 hook

Build `HOST.EXE` with `build.cmd` using MSVC 14.29 and the 19041 SDK.
Put it beside the `KEYDLL.DLL` made by the parent probe's `build.sh`.
The host uses KERNEL32's `LoadLibrary16` and WOW32's
`WOWCallback16Ex` to install the Win16 DLL keyboard hook on its flat
client task. F2 hides its window and sets a timer to exit. F5 on the
built-in desktop creates a different client task to run the hook.

```sh
python -B fixtures/run.py \
  fixtures/probe-win16-keyboard-hook/host/exit.plan.json \
  --setup win98 --exe PATH_TO_RUST_DOS --arg probe=PATH_TO_PROBE \
  --no-state-cache
```

Compare the overlay's `KEYHOOK.TXT` with `expected-hook.txt`. It
records two `task=other` callbacks for
hardware F5. The host then exits and DOS returns. The first desktop
hook candidate recorded both callbacks and the host's Win32 exit. Its
Win16 desktop client stayed alive and the DOS shell did not return.
