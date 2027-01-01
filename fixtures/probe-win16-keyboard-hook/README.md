# Win16 global keyboard hooks

The probe compares a global `WH_KEYBOARD` hook in a Win16 EXE with one
in a Win16 DLL. It records each F5 callback, its current task relative
to the installer, and the window messages the probe window receives.
The hook passes the event on. It does not show or focus a window.

## Run on Windows 98 SE

Build with `build.sh` and Open Watcom 2.0. Copy `exe/keyhook.exe` or
both files from `dll/` to a directory in a private Windows 98 SE guest.
Run `KEYHOOK.EXE`, then perform these actions in order.

1. Press F5 with the probe window focused.
2. Press F3 to post F5 down and up directly to the probe window.
3. Press F2 to hide the window for 15 guest seconds. Press F5 once
   while the Explorer desktop is visible. Wait for the probe window
   to return.
4. Press F4 to launch Notepad. With Notepad focused, press F5 and
   verify that Notepad inserts its date and time.

Each launch writes `C:\KEYHOOK.TXT`. Copy the log before running the
other variant. The results here are from Microsoft Windows 98 SE in
86Box 6.0 with a 486DX2, 32 MB, and S3 Trio64.

## Native results

For real F5 input with the probe focused, both variants observe
`HC_ACTION` before the window receives the respective key message.
The F3 control delivers both posted messages without invoking either
hook. With Explorer in front, only the DLL variant records F5. It
records the callbacks in a different task and records no F5 window
message. The DLL variant also reports a different task for Notepad's
F5. Notepad processes the same key and inserts the date and time.

The Explorer desktop is a receiver in this native test. The probe
makes no claim about a Windows session without a desktop shell.

The [Win32 host teardown replay](host/README.md) checks that the
desktop callback can run after a Win32 host installs the same DLL hook
and that the DOS shell returns after the host closes.
