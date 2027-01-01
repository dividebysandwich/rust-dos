# BuildCommDCB, the default port configuration and port names on 98 SE

This probe is for #1136, and its section 7 for #1135. It asks Windows
98 SE what `BuildCommDCBA`, `BuildCommDCBAndTimeoutsA`,
`GetDefaultCommConfigA`, `SetDefaultCommConfigA` and `CommConfigDialogA`
do, so that the built-in Windows does the same.

`commdcb.c` writes `C:\PRB\PRB.TXT`, ending with `done`. The last error is
set to 12345 before each call. Structures are filled with ABh first, and
in some cases with 00h or FFh, which shows the single bits that a call
writes. Each section runs in a thread of its own.

| Lines | What they ask |
| --- | --- |
| A text in quotes | `BuildCommDCBA` of it: the result and the whole DCB |
| 3 | `BuildCommDCBAndTimeoutsA` |
| 4 | `GetDefaultCommConfigA`: sizes and ports |
| 5 | `SetDefaultCommConfigA`, where Windows keeps the configuration, and what a port opened then has |
| 6 | The dialog, answered by a thread of the probe |
| 7 | Names that open a port |

A list's items in the dialog are logged only where they are numbers.
Words are Windows' own, and the log has `(a word)` for them.

`build.cmd` builds `commdcb.exe` with Open Watcom 2.

## The machine

The one of [probe-comm-events](../probe-comm-events/README.md): Windows 98
SE in 86Box 6.0, with a modem on COM1. COM2 has nothing on it, and there
is no COM3. The same command runs it, with `commdcb.exe` put at
`C:\PRB\COMMDCB.EXE`.

## What it shows

- `BuildCommDCBA` writes DCBlength, also when it fails, and then only what
  the text names. Success sets StopBits to 0, or to 2 for 110 bauds, where
  the text has none. A text that isn't valid gives error 87, and nothing
  else is written.
- The default configuration is the 28 bytes of a DCB in the port's
  registry key, under `System\CurrentControlSet\Services\Class\Ports`, and
  a line in the `[ports]` section of WIN.INI. A new port has 26 of them.
  An opened port doesn't take it.
- `SetDefaultCommConfigA` goes by the structure's dwSize, and not by its
  size argument. It doesn't check the DCB.
- The dialog returns the chosen values and changes no default. Its OK also
  clears the RTS control for Xon/Xoff and for no flow control. Cancel gives
  error 1223.
- `\\.\COM1` opens the port, as `COM1`, `COM1:` and `C:\COM1` do. `AUX`
  opens something that the comm functions don't take, and that leaves COM1
  free. So does `COM1.TXT`, and there is no `AUX:`.

The built-in Windows treats three of these names differently: `\\.\COM1`
isn't found there, `COM1.TXT` opens the port, and `AUX:` opens what `AUX`
does.

`BuildCommDCBAndTimeoutsA` without a COMMTIMEOUTS ends the program with an
illegal operation, so it isn't in the source.
