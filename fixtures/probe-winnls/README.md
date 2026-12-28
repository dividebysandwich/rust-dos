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

- On the English system each call gives 0. WINNLSEnableIME and
  WINNLSGetEnableStatus set the last error to 120
  (ERROR_CALL_NOT_IMPLEMENTED), and SM_DBCSENABLED is 0.
- On the Japanese one SM_DBCSENABLED is 1, and neither of the two changes
  the last error (77 before each). Without a window they give 0.
- Once the thread has a window, its flag is on. WINNLSEnableIME gives
  whether it was on, and any value but 0 turns it on.
  WINNLSGetEnableStatus reads the flag of the window's thread.
- For the desktop the status is 0.
- WINNLSGetIMEHotkey gives 0 on both. Its last error isn't in the logs.

`ime2.c`, built the same way, runs orders of calls in threads of their
own (`results-focus-win98se-ja-86box.txt`; its comment has the letters).

- For a handle of 0, or one that is no window's, the status is 0 until
  the thread has taken its messages (`v 0=0 0=0`, `v p 0=1`), and stays 0
  with a hidden window (`h p 0=0`). That fits the window with the focus,
  which a new window gets with its first messages. Turning the flag off
  and on again also makes it 1, without the messages and with a hidden
  window (`h V=1 0=0 +=0 0=1`).
- WINNLSEnableIME does nothing before the thread has a window
  (`-=0 v p w=1`), and nothing for the desktop (`v p D=0 w=1`,
  `v p -=1 E=0 w=0`), where it gives 0.
- A window of another thread has that thread's flag (`f=1`), and
  WINNLSEnableIME changes the caller's flag whatever window it names
  (`v F=1 0=0 f=1 w=0`).
- The Japanese system's Desktop and Start menu folders have names in
  half-width katakana, `C:\WINDOWS\<BD><C0><B0><C4> <D2><C6><AD><B0>` for
  the Start menu. The built-in Windows has the English ones for every
  locale (#5133).

The built-in Windows gives a new visible window the focus as it makes it,
so there the status for 0 is 1 without the messages. With a hidden window
it stays 0 after the flag has been off and on.
