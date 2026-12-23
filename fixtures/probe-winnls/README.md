# The input method functions of USER32, and the Start menu's folders

`ime.c` asks USER32's WINNLSGetEnableStatus, WINNLSEnableIME and
WINNLSGetIMEHotkey, which no header documents, before and after its
thread has a window. Brandish 4 calls the first two as it starts. It also
logs SM_DBCSENABLED and the folders under Explorer's `Shell Folders` in
the registry, with the bytes over 7Eh in hex.

Build it with MinGW-w64, and run it with `tools/guest_probe.py --kind
windows --run 'C:\PRB\IME.EXE' --log 'C:\PRB\IME.TXT' --done done`:

```sh
i686-w64-mingw32-gcc -O1 -mwindows -march=i486 -o ime.exe ime.c -ladvapi32
```

Both logs are from 86Box: `results-win98se-en-86box.txt` from the English
Windows 98 SE, and `results-win98se-ja-86box.txt` from the Japanese one.

## What they show

- On the English system each call gives 0, with the last error 120
  (ERROR_CALL_NOT_IMPLEMENTED), and SM_DBCSENABLED is 0.
- On the Japanese one SM_DBCSENABLED is 1, and no call changes the last
  error (77 before each). Without a window every call gives 0.
- Once the thread has a window, the flag is on. WINNLSEnableIME gives
  whether it was on, any value but 0 turns it on, and
  WINNLSGetEnableStatus reads it.
- A handle of 0, one that is no window's (1234h) and the window's own
  name the same flag. For the desktop the status is 0.
- WINNLSGetIMEHotkey gives 0 on both.
- The Japanese system's Desktop and Start menu folders have names in
  half-width katakana, `C:\WINDOWS\<BD><C0><B0><C4> <D2><C6><AD><B0>` for
  the Start menu. The built-in Windows has the English ones for every
  locale (#5133).

Several threads, and a window of another thread, weren't tried: the
built-in Windows keeps a flag for each thread.
